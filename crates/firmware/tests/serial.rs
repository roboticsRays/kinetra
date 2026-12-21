use solidarcad_firmware::{Scene, Simulation, compile};

const DEMO: &str = include_str!("../../../examples/SerialLed/SerialLed.ino");
const CIRCUIT: &str = include_str!("../../../examples/SerialLed/SerialLed.sldrcircuit");
fn setup(code: &str) -> (Scene, Simulation) {
    let scene = Scene::decode(CIRCUIT).unwrap();
    let mut sim = Simulation::new(compile(code).unwrap(), &scene).unwrap();
    sim.advance(&scene, 1).unwrap();
    (scene, sim)
}

#[test]
fn led_is_driven_by_commands_not_the_monitor() {
    let (scene, mut sim) = setup(DEMO);
    assert_eq!(sim.signals.led[2], 0);
    assert!(sim.serial.starts_with("1 — включить"));
    for (command, state, reply) in [
        ("1\r\n", 255, "Светодиод включён\n"),
        ("?\n", 255, "Светодиод включён\n"),
        ("x", 255, "Введите 1, 0 или ?\n"),
        ("0\r", 0, "Светодиод выключен\n"),
        ("?", 0, "Светодиод выключен\n"),
        ("1", 255, "Светодиод включён\n"),
    ] {
        let start = sim.serial.len();
        sim.serial_send(command).unwrap();
        assert_eq!(sim.serial_pending(), command.len());
        sim.advance(&scene, 0).unwrap();
        assert_eq!(sim.serial.len(), start);
        sim.advance(&scene, 1).unwrap();
        assert_eq!(sim.serial_pending(), 0);
        assert_eq!(sim.board.pwm[13], state);
        assert_eq!(sim.signals.led[2], state);
        assert_eq!(&sim.serial[start..], reply);
    }
    let mut broken = scene.clone();
    broken.wires.pop();
    sim.advance(&broken, 1).unwrap();
    assert_eq!(sim.signals.led[2], 0);
}

#[test]
fn read_peek_fifo_empty_and_delay() {
    let (s,mut m)=setup("void setup(){ Serial.println(Serial.peek()); Serial.println(Serial.read());delay(10); }
        void loop(){Serial.println(Serial.available()); Serial.println(Serial.peek());Serial.println(Serial.read());}");
    assert_eq!(m.serial, "-1\n-1\n");
    m.serial_send("A").unwrap();
    m.serial_send("B").unwrap();
    m.advance(&s, 9).unwrap();
    assert_eq!(m.serial_pending(), 2);
    m.advance(&s, 2).unwrap();
    assert_eq!(m.serial, "-1\n-1\n2\n65\n65\n1\n66\n66\n");
    assert_eq!(m.serial_pending(), 0);
}

#[test]
fn utf8_echo_and_character_literals() {
    let (s, mut m) = setup(
        r#"void setup(){Serial.print('\'');Serial.print('\\');Serial.print('\t'); Serial.write("ok");}
        void loop(){ if(Serial.available()){ char c=Serial.read(); Serial.print(c); } }"#,
    );
    m.serial_send("Привет! 🔵\r\n").unwrap();
    m.advance(&s, 30).unwrap();
    assert_eq!(m.serial, "'\\\tokПривет! 🔵\r\n");
    let (s, mut m) = setup(
        "void setup(){} void loop(){while(Serial.available()>0){Serial.write(Serial.read());}}",
    );
    m.serial_send("a\r\n012").unwrap();
    m.advance(&s, 1).unwrap();
    assert_eq!(m.serial, "a\r\n012");
}

#[test]
fn bounded_fifo_is_atomic_and_per_simulation() {
    let (s, mut m) = setup("void setup(){} void loop(){}");
    m.serial_send("first").unwrap();
    assert!(m.serial_send(&"я".repeat(2048)).is_err());
    assert_eq!(m.serial_pending(), 5);
    let next = Simulation::new(compile(DEMO).unwrap(), &s).unwrap();
    assert_eq!(next.serial_pending(), 0);
    for expr in [
        "Serial.peek(1)",
        "Serial.read(1)",
        "Serial.available(0)",
        "Serial.write()",
        "'ab'",
        "''",
    ] {
        assert!(compile(&format!("void setup(){{int x={expr};}} void loop(){{}}")).is_err());
    }
}

#[test]
fn sg90_moves_to_the_complete_serial_angle() {
    let scene = Scene::decode(include_str!(
        "../../../examples/SerialSG90/SerialSG90.sldrcircuit"
    ))
    .unwrap();
    let code = include_str!("../../../examples/SerialSG90/SerialSG90.ino");
    let mut sim = Simulation::new(compile(code).unwrap(), &scene).unwrap();
    sim.advance(&scene, 1).unwrap();
    assert_eq!(sim.angles[0], 90.);
    assert!(sim.serial.contains("Введите угол"));

    // Digits may arrive separately. No motion until the full command arrives.
    sim.serial_send("1").unwrap();
    sim.advance(&scene, 50).unwrap();
    assert_eq!(sim.signals.servo_target[0], Some(90));
    sim.serial_send("80\r\n").unwrap();
    sim.advance(&scene, 30).unwrap();
    assert_eq!(sim.signals.servo_target[0], Some(180));
    assert!((90.0..180.0).contains(&sim.angles[0]));
    sim.advance(&scene, 200).unwrap();
    assert_eq!(sim.angles[0], 180.);
    assert_eq!(sim.serial.matches("Задан угол 180°").count(), 1);
    for (command, angle) in [
        ("0\n", 0),
        ("7\r", 7),
        ("45\r\n", 45),
        ("135", 135),
        ("090\n", 90),
    ] {
        sim.serial.clear();
        sim.serial_send(command).unwrap();
        sim.advance(&scene, 500).unwrap();
        assert_eq!(sim.serial, format!("Задан угол {angle}°\n"));
        assert_eq!(sim.angles[0], f32::from(angle));
        assert_eq!(sim.signals.servo_target[0], Some(angle));
    }
    sim.serial.clear();
    sim.serial_send("\r\n-1\n181\n12.5\n4x\n999999999999999999999\n")
        .unwrap();
    sim.advance(&scene, 500).unwrap();
    assert_eq!(sim.serial.matches("Нужно целое").count(), 5);
    assert!(!sim.serial.contains("Задан угол"));
    assert_eq!(sim.angles[0], 90.);
    sim.serial_send("12\n150\n").unwrap();
    sim.advance(&scene, 500).unwrap();
    assert!(sim.serial.ends_with("Задан угол 12°\nЗадан угол 150°\n"));
    assert_eq!(sim.angles[0], 150.);
}
