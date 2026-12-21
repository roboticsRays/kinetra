use solidarcad_firmware::{Kind, Part, Pin, Scene, Simulation, Wire, cnc, compile};

const SHIELD: &str = include_str!("../../../examples/CncShield/CncShield.sldrcircuit");
const PROGRAM: &str = include_str!("../../../examples/CncShield/CncShield.ino");
const BARE: &str = include_str!("../../../examples/Stepper/Stepper.sldrcircuit");
const SWING: &str = include_str!("../../../examples/Stepper/Stepper.ino");
fn run(scene: &Scene, sketch: &str, ms: u32) -> Simulation {
    let mut m = Simulation::new(compile(sketch).unwrap(), scene).unwrap();
    m.advance(scene, ms).unwrap();
    m
}
#[test]
fn single_driver_and_shield_follow_real_wiring() {
    let s = Scene::decode(SHIELD).unwrap();
    assert_eq!(Scene::decode(&s.encode().unwrap()).unwrap(), s);
    assert!(s.shield_on_uno(&s.parts[0]));
    assert_eq!(s.driver_socket(&s.parts[1]), Some((0, 0)));
    let mut m = run(&s, PROGRAM, 250);
    assert_eq!(m.angles[2], 90.);
    assert_eq!(m.step_units[2], 800);
    assert!((m.signals.load_w[3] - 4.).abs() < 0.01);
    m.advance(&s, 1000).unwrap();
    assert_eq!(m.step_units[2], 3200);
    m.advance(&s, 1500).unwrap();
    assert_eq!(m.step_units[2], 0);
    let s = Scene::decode(BARE).unwrap();
    let mut m = run(&s, SWING, 650);
    assert_eq!(m.angles[1], 90.);
    m.advance(&s, 1000).unwrap();
    assert_eq!(m.angles[1], 0.);
    for n in 0..s.wires.len() {
        let mut bad = s.clone();
        bad.wires.remove(n);
        assert_eq!(run(&bad, SWING, 12).step_units[1], 0, "wire {n}");
    }
}
#[test]
fn disabled_unpowered_detached_and_broken_hold_position() {
    let mut s = Scene::decode(SHIELD).unwrap();
    for n in 0..s.wires.len() {
        let mut bad = s.clone();
        bad.wires.remove(n);
        assert_eq!(run(&bad, PROGRAM, 12).step_units[2], 0);
    }
    assert_eq!(
        run(&s, &PROGRAM.replace("EN_PIN, LOW", "EN_PIN, HIGH"), 12).step_units[2],
        0
    );
    s.parts[3].value = 3000;
    let m = run(&s, PROGRAM, 12);
    assert!(m.signals.overload[3]);
    assert_eq!(m.step_units[2], 0);
    s.parts[3].value = 24000;
    s.parts[3].millivolts = Some(5000);
    assert_eq!(run(&s, PROGRAM, 12).step_units[2], 0);
    s.parts[3].millivolts = Some(12000);
    s.parts[1].pos[0] += 10.;
    assert_eq!(run(&s, PROGRAM, 12).step_units[2], 0);
    s.parts[1].pos[0] -= 10.;
    s.board[0] += 10.;
    assert_eq!(run(&s, PROGRAM, 12).step_units[2], 0);
}
#[test]
fn axis_mapping_clone_microsteps_and_polarity() {
    for (a, (step, dir)) in [(2, 5), (3, 6), (4, 7), (12, 13), (2, 5)]
        .into_iter()
        .enumerate()
    {
        let mut s = Scene::decode(SHIELD).unwrap();
        let axis = a.min(3) as u8;
        if a == 4 {
            s.parts[0].value = 1;
        }
        s.parts[1].pos = cnc::socket(s.parts[0].pos, axis);
        for w in &mut s.wires[2..] {
            w.a.1 += 4 * axis;
        }
        let code = PROGRAM
            .replace("STEP_PIN = 2", &format!("STEP_PIN = {step}"))
            .replace("DIR_PIN = 5", &format!("DIR_PIN = {dir}"));
        s.parts[1].value = a as u64;
        assert_eq!(run(&s, &code, 10).step_units[2], 32 >> a);
        s.wires[2].b.1 = 1;
        s.wires[3].b.1 = 0;
        assert_eq!(run(&s, &code, 10).step_units[2], -(32 >> a));
    }
}
#[test]
fn submillisecond_edges_and_ms_pins() {
    let mut s = Scene::decode(BARE).unwrap();
    s.parts[1].value = 400;
    s.wires.push(Wire {
        a: Pin(1, 1),
        b: Pin(0, 20),
        color: 0,
        via: vec![],
    });
    let code = SWING.replace("delay(5);", "delayMicroseconds(125);");
    let m = run(&s, &code, 1);
    assert_eq!(m.step_units[1], 32);
    assert_eq!(m.angles[1], 1.8);
    for kind in [Kind::Nema17, Kind::A4988, Kind::CncShield] {
        let p = Part::new(kind, [0., 0.]);
        for k in 0..kind.ports() {
            let pad = p.pad(k);
            assert!(pad[0] < p.size()[0] && pad[1] < p.size()[1]);
            assert!((0..k).all(|n| p.pad(n) != pad));
        }
    }
}

#[test]
fn four_axes_share_enable_but_count_separate_edges() {
    let mut scene = Scene::decode(SHIELD).unwrap();
    for a in 1..4 {
        scene
            .parts
            .push(Part::new(Kind::A4988, cnc::socket(scene.parts[0].pos, a)));
        scene
            .parts
            .push(Part::new(Kind::Nema17, [740., 300. * a as f32]));
        for k in 0..4 {
            scene.wires.push(Wire {
                a: Pin(1, 13 + a * 4 + k),
                b: Pin(scene.parts.len(), k),
                color: 0,
                via: vec![],
            });
        }
    }
    let code = "void setup(){
        pinMode(8,OUTPUT);digitalWrite(8,LOW);
        pinMode(2,OUTPUT);pinMode(3,OUTPUT);pinMode(4,OUTPUT);pinMode(12,OUTPUT);
        pinMode(5,OUTPUT);pinMode(6,OUTPUT);pinMode(7,OUTPUT);pinMode(13,OUTPUT);
        digitalWrite(5,HIGH);digitalWrite(7,HIGH);
    }
    void loop(){
        for(int i=0;i<4;i++){
            if(i<1)digitalWrite(2,HIGH);
            if(i<2)digitalWrite(3,HIGH);
            if(i<3)digitalWrite(4,HIGH);
            digitalWrite(12,HIGH);
            delayMicroseconds(80);
            digitalWrite(2,LOW);digitalWrite(3,LOW);digitalWrite(4,LOW);digitalWrite(12,LOW);
            delayMicroseconds(80);
        }
        delay(10);
        digitalWrite(8,HIGH);
    }";
    let mut sim = run(&scene, code, 1);
    let pos = |m: &Simulation| [2, 5, 7, 9].map(|i| m.step_units[i]);
    assert_eq!(pos(&sim), [16, -32, 48, -64]);
    assert!((sim.signals.load_w[3] - 16.).abs() < 0.01);
    sim.advance(&scene, 40).unwrap();
    assert_eq!(pos(&sim), [16, -32, 48, -64]);
    assert_eq!(sim.signals.load_w[3], 0.);
}
