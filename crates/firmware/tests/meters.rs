use solidarcad_firmware::{Kind::*, *};

const DEMO: &str = include_str!("../../../examples/Meters/Meters.sldrcircuit");
const CODE: &str = include_str!("../../../examples/Meters/Meters.ino");

fn scene(parts: &[Kind]) -> Scene {
    Scene {
        parts: parts.iter().map(|&kind| Part::new(kind, [0.; 2])).collect(),
        ..Scene::default()
    }
}
fn connect(s: &mut Scene, wires: &[(usize, u8, usize, u8)]) {
    s.wires.extend(wires.iter().map(|&(i, a, j, b)| Wire {
        a: Pin(i, a),
        b: Pin(j, b),
        color: 0,
        via: vec![],
    }));
}
fn check(s: &Signals, id: usize, expected: f64) {
    let v = s.meter[id - 1].expect("connected meter");
    assert!(
        (v - expected).abs() < 1e-8,
        "meter {id} got {v}, expected {expected}"
    );
}

#[test]
fn pwm_example_tracks_voltage_and_current_and_preserves_wiring() {
    let s = Scene::decode(DEMO).unwrap();
    assert_eq!(Scene::decode(&s.encode().unwrap()).unwrap(), s);
    let mut m = Simulation::new(compile(CODE).unwrap(), &s).unwrap();
    for (ms, expected) in [(1, 5.), (3000, 514. * 5. / 1023.), (3000, 0.)] {
        m.advance(&s, ms).unwrap();
        check(&m.signals, 1, expected / 1000.);
        check(&m.signals, 2, expected);
    }
}

#[test]
fn series_parallel_and_reversed_probes() {
    let mut s = scene(&[
        Supply, Ammeter, Ammeter, Resistor, Resistor, Ammeter, Voltmeter,
    ]);
    s.parts[3].value = 1000;
    s.parts[4].value = 2000;
    connect(
        &mut s,
        &[
            (1, 0, 2, 0),
            (2, 1, 3, 1),
            (3, 0, 4, 0),
            (2, 1, 5, 0),
            (4, 1, 6, 0),
            (5, 1, 6, 0),
            (6, 1, 1, 1),
            (7, 0, 5, 1),
            (7, 1, 5, 0),
        ],
    );
    let a = inspect(&s).unwrap();
    check(&a, 2, 0.0075);
    check(&a, 3, -0.005);
    check(&a, 6, 0.0075);
    check(&a, 7, -5.);
    assert!((a.load_w[0] - 0.0375).abs() < 1e-6);
    s.parts[0].value = 10;
    let tripped = inspect(&s).unwrap();
    assert!(tripped.overload[0]);
    check(&tripped, 2, 0.);
    check(&tripped, 7, 0.);
}

#[test]
fn divider_floating_terminal_short_and_bypass() {
    let mut s = scene(&[Supply, Resistor, Ammeter, Resistor, Voltmeter, Voltmeter]);
    s.parts[0].millivolts = Some(9123);
    s.parts[1].value = 2000;
    s.parts[3].value = 1000;
    connect(
        &mut s,
        &[
            (1, 0, 2, 0),
            (2, 1, 3, 0),
            (3, 1, 4, 0),
            (4, 1, 1, 1),
            (5, 0, 4, 0),
            (5, 1, 1, 1),
            (6, 1, 1, 1),
        ],
    );
    let a = inspect(&s).unwrap();
    check(&a, 3, 0.003041);
    check(&a, 5, 3.041);
    assert_eq!(a.meter[5], None);
    connect(&mut s, &[(3, 0, 3, 1)]);
    assert_eq!(inspect(&s).unwrap().meter[2], None);
    s.wires.pop();
    connect(&mut s, &[(1, 0, 3, 0), (1, 1, 3, 1)]);
    assert!(inspect(&s).err().unwrap().contains("амперметр"));
}

#[test]
fn breadboard_led_measures_forward_drop_and_same_current_on_both_sides() {
    let mut s = Scene::blink();
    let mut before = s.wires[0].clone();
    before.a = Pin(4, 1);
    s.wires[0].b = Pin(4, 0);
    s.wires.push(before);
    for kind in [Ammeter, Voltmeter, Ammeter] {
        s.parts.push(Part::new(kind, [0.; 2]));
    }
    s.wires[1].a = Pin(6, 0);
    connect(&mut s, &[(5, 0, 3, 0), (5, 1, 3, 1), (6, 1, 0, GND)]);
    let mut m = Simulation::new(
        compile(include_str!("../../../examples/Blink/Blink.ino")).unwrap(),
        &s,
    )
    .unwrap();
    m.advance(&s, 1).unwrap();
    check(&m.signals, 4, 3. / 330.);
    check(&m.signals, 5, 2.);
    check(&m.signals, 6, 3. / 330.);
    m.advance(&s, 500).unwrap();
    check(&m.signals, 4, 0.);
    check(&m.signals, 5, 0.);
}

#[test]
fn series_motor_and_internal_pullup() {
    let mut s = scene(&[Supply, Resistor, Ammeter, TtMotor, Voltmeter, Ammeter]);
    s.parts[1].value = 25;
    connect(
        &mut s,
        &[
            (1, 0, 2, 0),
            (2, 1, 3, 0),
            (3, 1, 4, 0),
            (4, 1, 1, 1),
            (5, 0, 4, 0),
            (5, 1, 4, 1),
        ],
    );
    let a = inspect(&s).unwrap();
    check(&a, 3, 0.1);
    check(&a, 5, 2.5);
    assert_eq!(a.meter[5], None);
    let mut s = scene(&[Ammeter]);
    s.has_board = true;
    connect(&mut s, &[(0, 2, 1, 0), (1, 1, 0, GND)]);
    let mut m = Simulation::new(
        compile("void setup(){pinMode(2,INPUT_PULLUP);} void loop(){}").unwrap(),
        &s,
    )
    .unwrap();
    m.advance(&s, 1).unwrap();
    check(&m.signals, 1, 0.00025);
}

#[test]
fn capacitor_current_decays_and_voltage_rises() {
    let mut s = scene(&[Supply, Resistor, Ammeter, Electrolytic, Voltmeter]);
    s.parts[1].value = 1000;
    connect(
        &mut s,
        &[
            (1, 0, 2, 0),
            (2, 1, 3, 0),
            (3, 1, 4, 0),
            (4, 1, 1, 1),
            (5, 0, 4, 0),
            (5, 1, 4, 1),
        ],
    );
    let mut m = Simulation::new(compile(CODE).unwrap(), &s).unwrap();
    m.advance(&s, 1).unwrap();
    check(&m.signals, 3, 5. / 1010.);
    check(&m.signals, 5, 5. / 101.);
    m.advance(&s, 999).unwrap();
    assert!(m.signals.meter[2].unwrap() < 1e-6);
    assert!(m.signals.meter[4].unwrap() > 4.99);
}

#[test]
fn bridge_meters_read_motor_and_supply_currents() {
    let mut s = Scene::decode(include_str!(
        "../../../examples/NanoN20/NanoN20.sldrcircuit"
    ))
    .unwrap();
    for (i, id) in [(5, 4), (7, 5)] {
        let p = s.wires[i].b;
        s.parts.push(Part::new(Ammeter, [0.; 2]));
        s.wires[i].b = Pin(id, 0);
        connect(&mut s, &[(id, 1, p.0, p.1)]);
    }
    let mut m = Simulation::new(
        compile(include_str!("../../../examples/NanoN20/NanoN20.ino")).unwrap(),
        &s,
    )
    .unwrap();
    m.advance(&s, 1).unwrap();
    for i in [3, 4] {
        assert!((m.signals.meter[i].unwrap() - 0.15).abs() < 0.0002);
    }
    m.advance(&s, 5000).unwrap();
    check(&m.signals, 4, 0.);
    check(&m.signals, 5, 0.);
}
