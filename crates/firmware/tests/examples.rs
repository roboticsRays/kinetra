use solidarcad_firmware::{Scene, Simulation, compile};

macro_rules! example {
    ($name:literal) => {{
        let scene = Scene::decode(include_str!(concat!(
            "../../../examples/",
            $name,
            "/",
            $name,
            ".sldrcircuit"
        )))
        .unwrap();
        assert_eq!(Scene::decode(&scene.encode().unwrap()).unwrap(), scene);
        let sketch = compile(include_str!(concat!(
            "../../../examples/",
            $name,
            "/",
            $name,
            ".ino"
        )))
        .unwrap();
        let mut sim = Simulation::new(sketch, &scene).unwrap();
        sim.advance(&scene, 1).unwrap();
        (scene, sim)
    }};
}

#[test]
fn traffic_lights_follow_all_four_phases() {
    let (scene, mut sim) = example!("TrafficLight");
    let red = [255, 0, 0];
    let amber = [255, 120, 0];
    let green = [0, 230, 70];
    let off = [0; 3];
    for (ms, lights) in [
        (0, [red, off, off]),
        (3000, [red, amber, off]),
        (1000, [off, off, green]),
        (3000, [off, amber, off]),
        (1000, [red, off, off]),
    ] {
        sim.advance(&scene, ms).unwrap();
        assert_eq!(sim.pixels(0), lights);
    }
}

#[test]
fn dimmer_tracks_knob_through_pwm_and_resistor() {
    let (mut scene, mut sim) = example!("Dimmer");
    for value in [0, 512, 1023] {
        scene.parts[2].value = value;
        sim.advance(&scene, 55).unwrap();
        assert_eq!(sim.signals.led[0], (value / 4) as u8);
        assert!(!sim.signals.missing_resistor);
    }
}

#[test]
fn chained_meter_responds_across_the_join() {
    let (mut scene, mut sim) = example!("LevelMeter");
    for (value, n) in [(0, 0), (512, 5), (1023, 10)] {
        scene.parts[2].value = value;
        sim.advance(&scene, 50).unwrap();
        let pixels: Vec<_> = (0..2)
            .flat_map(|i| sim.pixels(i).iter().copied().take(5))
            .collect();
        assert_eq!(pixels.len(), 10);
        assert_eq!(pixels.iter().filter(|&&c| c != [0; 3]).count(), n);
        if n == 10 {
            assert_eq!(pixels[5], [0, 210, 80]);
            assert_eq!(pixels[6], [255, 155, 0]);
            assert_eq!(pixels[9], [255, 25, 0]);
        }
    }
}

#[test]
fn capacitor_timing_depends_on_actual_capacitance() {
    let (mut scene, mut sim) = example!("RCTimer");
    assert_eq!(sim.board.pwm[13], 255);
    sim.advance(&scene, 1700).unwrap();
    assert_eq!(sim.board.pwm[13], 0);
    assert!(
        sim.serial
            .lines()
            .any(|v| v.trim().parse::<i32>().unwrap() >= 800)
    );
    sim.advance(&scene, 1500).unwrap();
    assert_eq!(sim.board.pwm[13], 255);
    let (_, mut slower) = example!("RCTimer");
    scene.parts[1].value *= 2;
    slower.advance(&scene, 1700).unwrap();
    assert_eq!(slower.board.pwm[13], 255);
}

#[test]
fn motor_controller_has_stop_in_the_middle() {
    let (mut scene, mut sim) = example!("MotorKnob");
    for (value, rpm) in [(1023, 200.), (512, 0.), (0, -200.)] {
        scene.parts[2].value = value;
        sim.advance(&scene, 1250).unwrap();
        assert!((sim.motors[1].rpm - rpm).abs() < 1.);
    }
}

#[test]
fn tt_wheel_brakes_and_holds_before_each_reversal() {
    let scene = Scene::decode(include_str!(
        "../../../examples/TTWheel/Arduino/TTWheel.sldrcircuit"
    ))
    .unwrap();
    let sketch = compile(include_str!(
        "../../../examples/TTWheel/Arduino/TTWheel.ino"
    ))
    .unwrap();
    let mut sim = Simulation::new(sketch, &scene).unwrap();
    for speed in [42., -42., 42.] {
        sim.advance(&scene, 1000).unwrap();
        assert!((sim.motors[1].rpm - speed).abs() < 0.1);
        sim.advance(&scene, 2300).unwrap();
        assert_eq!(sim.motors[1].rpm, 0.);
        let stopped = sim.motors[1].angle;
        sim.advance(&scene, 600).unwrap();
        assert_eq!(sim.motors[1].angle, stopped);
    }
}

#[test]
fn dual_drive_turns_reverses_and_brakes() {
    let (scene, mut sim) = example!("TwinDrive");
    for (ms, left, right) in [
        (900, 200., 200.),
        (2000, 200., -200.),
        (1500, -200., -200.),
        (2000, 0., 0.),
    ] {
        sim.advance(&scene, ms).unwrap();
        assert!((sim.motors[1].rpm - left).abs() < 1.);
        assert!((sim.motors[2].rpm - right).abs() < 1.);
    }
}
