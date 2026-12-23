use super::*;
use std::time::Instant;

#[test]
#[ignore = "requires a hardware GPU, manual release benchmark"]
fn linked_contact_frames() -> Result<()> {
    let state = device()?;
    let screen = output(&state);
    let mut scene = robot_scene(87)?.bench_linked_motion()?;
    let camera = Camera {
        yaw: 0.15,
        tilt: 0.67,
        zoom: 1.32,
        ..Default::default()
    };
    scene.save_orientation(camera);
    scene.bench_contacts("all");
    let bytes = scene.bytes()?;
    let scene = File::restore(serde_json::from_slice(&bytes)?)?;
    assert_eq!(scene.parts.len(), 100);
    println!(
        "LINKED parts={} triangles={}",
        scene.parts.len(),
        scene
            .parts
            .iter()
            .map(|p| p.mesh.triangles.len())
            .sum::<usize>()
    );
    if let Some(dir) = std::env::var_os("KINETRA_BENCH_IMAGES") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(Path::new(&dir).join("linked-100.sldrcad"), &bytes)?;
    }
    let mut reference = vec![];
    for mode in ["off", "group", "all"] {
        let mut w = Workbench::new(1, 100, SIZE);
        w.editor.load_placed_sample()?;
        w.editor.doc = scene.clone();
        w.editor.doc.bench_contacts(mode);
        w.editor.enable_gpu(&state);
        w.editor.camera = camera;
        for _ in 0..3 {
            draw(&mut w, &state, &screen, vec![]);
        }
        let r = w.editor.nav.scene_frame.unwrap().0;
        let path = w.editor.bench_steps(r, 0, 44);
        draw(&mut w, &state, &screen, vec![Event::PointerMoved(path[0])]);
        draw(&mut w, &state, &screen, vec![button(path[0], true)]);
        assert!(w.editor.dragging_joint());
        let mut times = vec![];
        for i in 1..=35 {
            let t = Instant::now();
            let ui = draw(&mut w, &state, &screen, vec![Event::PointerMoved(path[i])]);
            let ms = t.elapsed().as_secs_f64() * 1000.;
            let poses = w
                .editor
                .doc
                .parts
                .iter()
                .map(|p| p.spec.component.pose)
                .collect::<Vec<_>>();
            let angle = w.editor.doc.bench_coordinates()[0];
            assert!(
                (angle - (i as f64 * 0.055).to_degrees()).abs() < 0.01,
                "{mode} frame {i} angle {angle}: {}",
                w.editor.message
            );
            for (j, pose) in poses.iter().enumerate() {
                let old = scene.parts[j].spec.component.pose;
                if (87..99).contains(&j) {
                    let delta = if j < 93 { 0.6 } else { -0.6 } * angle;
                    assert!((pose.t[0] - old.t[0] - delta).abs() < 1e-6);
                } else {
                    assert_eq!(*pose != old, j == 1);
                }
            }
            if mode == "off" {
                reference.push(poses);
            } else {
                assert!(poses == reference[i - 1]);
            }
            if i > 5 {
                let gpu = &w.editor.gpu.as_ref().unwrap().stats;
                assert_eq!(
                    (gpu.instances, gpu.reused, gpu.meshes),
                    (13, 87, 0),
                    "{gpu:?}"
                );
                times.push([ms, ui, ms - ui]);
            }
            if matches!(i, 1 | 10 | 20 | 35) {
                let exact = w
                    .editor
                    .doc
                    .parts
                    .iter()
                    .filter(|part| part.world_body.get().is_some())
                    .count();
                println!("STEP {mode} i={i} ms={ms:.3} exact={exact}");
            }
        }
        let [total, ui, finish] = [0, 1, 2].map(|j| {
            times.sort_by(|a, b| a[j].total_cmp(&b[j]));
            (times[14][j] + times[15][j]) / 2.
        });
        times.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let t = Instant::now();
        draw(&mut w, &state, &screen, vec![button(path[35], false)]);
        let release = t.elapsed().as_secs_f64() * 1000.;
        assert!(!w.editor.dragging_joint());
        assert!(
            w.editor
                .doc
                .parts
                .iter()
                .zip(&reference[34])
                .all(|(p, q)| p.spec.component.pose == *q)
        );
        println!(
            "CONTACT {mode} total={total:.3} p95={:.3} max={:.3} ui={ui:.3} finish={finish:.3} release={release:.3}",
            times[28][0], times[29][0]
        );
        // After the measured interval, try crossing the stop with the right follower.
        let path = w.editor.bench_steps(r, 0, 9);
        draw(&mut w, &state, &screen, vec![Event::PointerMoved(path[0])]);
        draw(&mut w, &state, &screen, vec![button(path[0], true)]);
        assert!(w.editor.dragging_joint());
        draw(&mut w, &state, &screen, vec![Event::PointerMoved(path[9])]);
        let blocked = w.editor.message.contains("Контакт");
        assert_eq!(blocked, mode != "off", "{mode}: {}", w.editor.message);
        draw(&mut w, &state, &screen, vec![button(path[9], false)]);
        let after = w.editor.doc.parts[94].spec.component.pose.t[0];
        assert_eq!(after < 380., mode == "off");
        println!("STOP {mode} blocked={blocked} x={after:.3}");
    }
    Ok(())
}
