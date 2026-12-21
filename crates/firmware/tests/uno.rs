use solidarcad_firmware::{
    breadboard::{self as bb, COLS},
    *,
};

const BLINK: &str = include_str!("../../../examples/Blink/Blink.ino");
fn run(scene: &Scene, source: &str, ms: u32) -> Simulation {
    let mut sim = Simulation::new(compile(source).unwrap(), scene).unwrap();
    sim.advance(scene, ms).unwrap();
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

#[test]
fn blink_runs_on_the_actual_wiring() {
    let scene = Scene::blink();
    let mut sim = run(&scene, BLINK, 500);
    assert_eq!(sim.signals.led[2], 255);
    assert!(!sim.signals.missing_resistor);
    assert_eq!(sim.signals.at(Pin(1, 3)), Some(1023));
    assert_eq!(sim.serial, "ON\n");
    sim.advance(&scene, 500).unwrap();
    assert_eq!(sim.signals.led[2], 0);
    sim.advance(&scene, 1).unwrap();
    assert_eq!(sim.serial, "ON\nOFF\nON\n");
    assert_eq!(sim.signals.led[2], 255);
    assert_eq!(run(&scene, &BLINK.replace("13", "12"), 5).signals.led[2], 0);
    assert_eq!(
        run(&scene, &BLINK.replace("500", "75"), 76).signals.led[2],
        0
    );
}

#[test]
fn broken_reversed_detached_or_bridged() {
    let mut scene = Scene::blink();
    let mut broken = scene.clone();
    broken.wires.pop();
    assert_eq!(run(&broken, BLINK, 20).signals.led[2], 0);
    scene.parts[2].pos[0] += bb::PITCH;
    assert_eq!(run(&scene, BLINK, 20).signals.led[2], 0);
    scene.parts[2].pos[0] -= bb::PITCH;
    scene.parts[1].pos[1] += 5.;
    assert_eq!(run(&scene, BLINK, 20).signals.led[2], 0);
    scene.parts[1].pos[1] -= 5.;
    scene.wires[0].a = Pin(0, GND);
    scene.wires[1].a = Pin(0, 13);
    assert_eq!(run(&scene, BLINK, 20).signals.led[2], 0);
    scene.remove(2);
    scene.wires = vec![wire(Pin(0, 13), Pin(2, 0)), wire(Pin(2, 1), Pin(0, GND))];
    let direct = run(&scene, BLINK, 20);
    assert_eq!(direct.signals.led[1], 255);
    assert!(direct.signals.missing_resistor);
    scene.wires.push(wire(Pin(0, GND), Pin(2, 0)));
    let mut short = Simulation::new(compile(BLINK).unwrap(), &scene).unwrap();
    assert!(short.advance(&scene, 1).unwrap_err().contains("замыкание"));
}

#[test]
fn strips_separate_gap_columns_rails_and_boards() {
    let mut scene = Scene::blink();
    scene.parts.push(Part {
        kind: Kind::Breadboard,
        drive: 0,
        shaft: None,
        device: None,
        pos: [5., 15.],
        value: 0,
        millivolts: None,
        vertical: false,
    });
    scene.wires = vec![
        wire(Pin(0, VCC), Pin(1, 0)),
        wire(Pin(0, GND), Pin(1, 10 * COLS)),
    ];
    let s = inspect(&scene).unwrap();
    for h in 0..bb::HOLES {
        let v = if h % COLS == 0 && h / COLS < 5 {
            Some(1023)
        } else if h / COLS == 10 {
            Some(0)
        } else {
            None
        };
        assert_eq!(s.at(Pin(1, h)), v);
        assert_eq!(s.at(Pin(4, h)), None);
    }
    assert_eq!(s.at(Pin(usize::MAX, 0)), None);
    scene.wires.push(wire(Pin(0, VCC), Pin(1, 10 * COLS + 16)));
    assert!(inspect(&scene).is_err());
    scene.wires.pop();
    scene.wires[0].b = Pin(1, bb::HOLES);
    assert!(scene.check().is_err());
}

#[test]
fn sketch_delay_pwm_and_errors() {
    let mut scene = Scene::blink();
    scene.wires[0].a = Pin(0, 6);
    let code = "#define LED 6\nvoid setup(){delay(10);} void loop(){for(int i=1;i<=3;i++){fade(i*64);}} void fade(int n){analogWrite(LED,n);delay(50);}";
    let mut s = run(&scene, code, 10);
    assert_eq!(s.signals.led[2], 0);
    for level in [64, 128, 192, 64] {
        s.advance(&scene, 50).unwrap();
        assert_eq!(s.signals.led[2], level);
    }
    assert!(
        compile("void setup(){}\nvoid loop(){ unknown(); }")
            .err()
            .unwrap()
            .contains("Строка 2")
    );
    assert!(compile("void setup(){} void loop(){ delay(10) }").is_err());
    for statement in ["while(true){}", "digitalWrite(22,HIGH);", "int x=1/0;"] {
        let code = format!("void setup(){{}} void loop(){{ {statement} }}");
        let mut sim = Simulation::new(compile(&code).unwrap(), &scene).unwrap();
        assert!(sim.advance(&scene, 200).unwrap_err().contains("Строка"));
    }
}

#[test]
fn scene_roundtrip_and_delete() {
    let mut scene = Scene::blink();
    assert_eq!(
        Scene::decode(include_str!("../../../examples/Blink/Blink.sldrcircuit")).unwrap(),
        scene
    );
    let json = scene.encode().unwrap();
    assert_eq!(Scene::decode(&json).unwrap(), scene);
    assert!(Scene::decode(&json.replace("/2", "/4")).is_err());
    scene.wires.push(wire(Pin(2, 0), Pin(3, 0)));
    scene.remove(1);
    assert_eq!(scene.wires[0].a, Pin(1, 0));
    assert_eq!(scene.wires[0].b, Pin(2, 0));
    assert_eq!(scene.wires.len(), 1);
    scene.check().unwrap();
}
#[test]
fn legacy_blink_keeps_physical_contacts() {
    let old = Scene::decode(include_str!("blink-v1.sldrcircuit")).unwrap();
    assert_eq!(old.wires[1].a, Pin(0, GND));
    assert_eq!(run(&old, BLINK, 30).signals.led[2], 255);
    assert_eq!(Scene::decode(&old.encode().unwrap()).unwrap(), old);
}

#[test]
fn uno_headers_share_nets_but_retain_pad_ids() {
    let mut scene = Scene::blink();
    let code = "void setup(){pinMode(SDA,OUTPUT);digitalWrite(A4,HIGH);pinMode(A5,OUTPUT);digitalWrite(SCL,HIGH);pinMode(SCK,OUTPUT);digitalWrite(13,HIGH);} void loop(){}";
    let sim = run(&scene, code, 5);
    for p in [uno::SCL, uno::SDA, 18, 19, uno::IOREF, 33, 34, 39] {
        assert_eq!(sim.signals.at(Pin(0, p)), Some(1023));
    }
    for p in [GND, uno::GND1, uno::GND2, 37, 43] {
        assert_eq!(sim.signals.at(Pin(0, p)), Some(0));
    }
    assert_eq!(sim.signals.at(Pin(0, uno::V3)), Some(675));
    scene.wires.push(wire(Pin(0, uno::V3), Pin(0, uno::GND2)));
    assert!(inspect(&scene).is_err());
    scene.wires.last_mut().unwrap().a = Pin(0, uno::NC);
    assert!(scene.check().is_err());
    scene.wires.last_mut().unwrap().a = Pin(0, uno::COUNT);
    assert!(scene.check().is_err());
}

#[test]
fn circuit_has_no_page_boundary() {
    let empty = Scene::default();
    assert!(!empty.has_board && empty.parts.is_empty() && empty.wires.is_empty());
    assert_eq!(Scene::decode(&empty.encode().unwrap()).unwrap(), empty);
    for shift in [[-4000., -2800.], [7500., 6000.], [-4200., 840.]] {
        let mut scene = Scene::blink();
        let translate = |p: &mut [f32; 2]| {
            p[0] += shift[0];
            p[1] += shift[1];
        };
        translate(&mut scene.board);
        for part in &mut scene.parts {
            translate(&mut part.pos);
        }
        for wire in &mut scene.wires {
            wire.via.iter_mut().for_each(translate);
        }
        let reloaded = Scene::decode(&scene.encode().unwrap()).unwrap();
        assert_eq!(reloaded, scene);
        assert_eq!(run(&reloaded, BLINK, 200).signals.led[2], 255);
    }
    let mut scene = Scene::blink();
    scene.wires[0].via[0][0] = f32::NAN;
    assert!(scene.encode().is_err());
    let mut scene = Scene::blink();
    scene.parts[0].pos[1] = f32::INFINITY;
    assert!(scene.check().is_err());
    let mut scene = Scene::blink();
    scene.board[0] = f32::NEG_INFINITY;
    assert!(scene.check().is_err());
}

#[test]
fn pot_controls_wired_strip_and_preserves_settings() {
    let source = include_str!("../../../examples/Rainbow/Rainbow.ino");
    let mut scene = Scene::decode(include_str!(
        "../../../examples/Rainbow/Rainbow.sldrcircuit"
    ))
    .unwrap();
    let mut sim = run(&scene, source, 5);
    assert_eq!(sim.signals.at(Pin(0, 14)), Some(768));
    assert_eq!(sim.pixels(0).len(), 8);
    assert_ne!(sim.pixels(0)[0], sim.pixels(0)[4]);
    scene.parts[1].value = 0;
    sim.advance(&scene, 45).unwrap();
    assert!(sim.pixels(0).iter().all(|c| *c == [0; 3]));
    scene.parts[1].value = 1023;
    scene.parts[0].value = 4;
    scene.parts.push(Part::new(Kind::Ws2812b, [890., 128.]));
    for k in 0..3 {
        scene.wires.push(wire(Pin(1, 3 + k), Pin(3, k)));
    }
    let test = "#include <Adafruit_NeoPixel.h>\nAdafruit_NeoPixel led=Adafruit_NeoPixel(8,6);void setup(){led.begin();led.clear();led.setPixelColor(4,led.Color(255,45,11));led.show();}void loop(){}";
    let sim = run(&scene, test, 10);
    assert_eq!(sim.pixels(2)[0], [255, 45, 11]);
    assert_eq!(sim.pixels(0)[0], [0; 3]);
    assert_eq!(Scene::decode(&scene.encode().unwrap()).unwrap(), scene);
    scene.wires.remove(0);
    assert!(run(&scene, test, 10).pixels(2).is_empty());
    scene.parts[0].value = 0;
    assert!(scene.check().is_err());
}

#[test]
fn resistance_capacitance_and_analog_read() {
    let mut s = Scene::blink();
    s.parts[1].value = 3300;
    assert!((25..=26).contains(&run(&s, BLINK, 1).signals.led[2]));
    s.parts = vec![
        Part::new(Kind::Resistor, [0., 0.]),
        Part::new(Kind::Electrolytic, [150., 0.]),
    ];
    s.parts[0].value = 10_000;
    s.wires = vec![
        wire(Pin(0, VCC), Pin(1, 0)),
        wire(Pin(1, 1), Pin(2, 0)),
        wire(Pin(2, 1), Pin(0, GND)),
        wire(Pin(2, 0), Pin(0, 14)),
    ];
    let code = "void setup(){}void loop(){}";
    let v = |s: &Scene| run(s, code, 1000).signals.at(Pin(0, 14)).unwrap();
    assert!((645..=648).contains(&v(&s)));
    s.parts[1].value = 200_000_000;
    assert!((401..=404).contains(&v(&s)));
    s.parts[1] = Part::new(Kind::Ceramic, [150., 0.]);
    assert_eq!(v(&s), 1023);
    s.parts[1] = Part::new(Kind::Resistor, [150., 0.]);
    s.parts[1].value = 10_000;
    assert_eq!(v(&s), 512);
    assert_eq!(Scene::decode(&s.encode().unwrap()).unwrap(), s);
}

#[test]
fn bridge_power_enable_direction_and_pwm() {
    let mut s = Scene::default();
    s.has_board = true;
    s.parts.push(Part::new(Kind::L298N, [0., 0.]));
    for (p, k) in [
        (0, VCC),
        (1, GND),
        (2, VCC),
        (4, 13),
        (5, GND),
        (6, GND),
        (7, VCC),
        (3, 6),
    ] {
        s.wires.push(wire(Pin(0, k), Pin(1, p)));
    }
    let sim = run(&s, BLINK, 50);
    for (k, v) in [(9, 1023), (10, 0), (11, 0), (12, 1023)] {
        assert_eq!(sim.signals.at(Pin(1, k)), Some(v));
    }
    s.parts[0].value = 2;
    assert_eq!(run(&s, BLINK, 50).signals.at(Pin(1, 9)), None);
    let code =
        "void setup(){pinMode(13,OUTPUT);digitalWrite(13,HIGH);analogWrite(6,128);}void loop(){}";
    assert!((512..=515).contains(&run(&s, code, 10).signals.at(Pin(1, 9)).unwrap()));
    s.wires.remove(0);
    assert!(run(&s, BLINK, 50).signals.unpowered[0]);
    assert_eq!(run(&s, BLINK, 50).signals.at(Pin(1, 12)), None);
}

const TT_CODE: &str = include_str!("../../../examples/MotorTT/MotorTT.ino");
fn tt_demo() -> Scene {
    Scene::decode(include_str!(
        "../../../examples/MotorTT/MotorTT.sldrcircuit"
    ))
    .unwrap()
}
#[test]
fn tt_demo_ramps_coasts_and_reverses() {
    let scene = tt_demo();
    assert_eq!(Scene::decode(&scene.encode().unwrap()).unwrap(), scene);
    let mut sim = run(&scene, TT_CODE, 50);
    let m = sim.motors[1];
    assert!(m.rpm > 10. && m.rpm < 190. && m.angle > 0.);
    assert_eq!(m.voltage, Some(5.));
    sim.advance(&scene, 0).unwrap();
    assert_eq!(sim.motors[1].angle, m.angle);
    sim.advance(&scene, 2450).unwrap();
    assert!((sim.motors[1].rpm - 200.).abs() < 0.1);
    sim.advance(&scene, 150).unwrap();
    assert!(sim.motors[1].voltage.is_none());
    assert!(sim.motors[1].rpm > 5. && sim.motors[1].rpm < 150.);
    sim.advance(&scene, 1350).unwrap();
    assert_eq!(sim.motors[1].rpm, 0.);
    sim.advance(&scene, 1000).unwrap();
    assert!((sim.motors[1].rpm + 100.).abs() < 1.);
    assert!(sim.motors[1].voltage.unwrap() < -2.4);
    assert_eq!(sim.signals.drive, [0; 2]);
}
#[test]
fn tt_polarity_open_leads_and_independent_motors() {
    let mut s = tt_demo();
    s.parts.push(Part::new(Kind::TtMotor, [950., 30.]));
    s.wires.push(wire(Pin(1, 9), Pin(3, 0)));
    s.wires.push(wire(Pin(1, 10), Pin(3, 1)));
    let mut sim = run(&s, TT_CODE, 500);
    assert!(sim.motors[2].rpm < -190.);
    assert_eq!(sim.motors[1].rpm, -sim.motors[2].rpm);
    s.wires.pop();
    sim.advance(&s, 1600).unwrap();
    assert_eq!(sim.motors[2].rpm, 0.);
    assert!(sim.motors[1].rpm > 190.);
    s.wires.push(wire(Pin(1, 9), Pin(3, 1)));
    let stopped = run(&s, TT_CODE, 150);
    assert_eq!(stopped.motors[2].voltage, Some(0.));
    assert_eq!(stopped.motors[2].rpm, 0.);
    s.wires.remove(4);
    assert_eq!(run(&s, TT_CODE, 200).motors[1].rpm, 0.);
    s.wires.push(wire(Pin(2, 2), Pin(0, GND)));
    assert!(s.check().is_err());
}

#[test]
fn tt_dual_bridge_brakes_enabled_channel_and_coasts_disabled_one() {
    let mut scene = tt_demo();
    scene.parts.push(Part::new(Kind::TtMotor, [950., 30.]));
    // Both channels follow the same direction pins. Only A uses PWM.
    scene.wires.extend([
        wire(Pin(0, 8), Pin(1, 6)),
        wire(Pin(0, 7), Pin(1, 7)),
        wire(Pin(1, 12), Pin(3, 0)),
        wire(Pin(1, 11), Pin(3, 1)),
    ]);
    let mut sim = run(&scene, TT_CODE, 2500);
    assert!(sim.motors[1].rpm > 190.);
    assert_eq!(sim.motors[1].rpm, sim.motors[2].rpm);
    sim.advance(&scene, 150).unwrap();
    assert_eq!(sim.motors[1].voltage, None);
    assert_eq!(sim.motors[2].voltage, Some(0.));
    assert!(sim.motors[1].rpm > 70. && sim.motors[2].rpm < 5.);
    sim.advance(&scene, 2350).unwrap();
    assert!((sim.motors[1].rpm + 100.).abs() < 1.);
    assert!((sim.motors[2].rpm + 200.).abs() < 1.);
}
