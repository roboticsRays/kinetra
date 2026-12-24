use super::*;
use std::time::Instant;

#[test]
#[ignore = "manual release benchmark, requires a hardware GPU"]
fn mechanism_bank_frames() -> Result<()> {
    let variant = match std::env::var("KINETRA_BANK_VARIANT").as_deref() {
        Ok("original") => "original",
        Ok("bounds") => "bounds",
        _ => "current",
    };
    assembly::BANK_VARIANT.set(variant);
    println!("VARIANT {variant}");
    let state = device()?;
    let screen = output(&state);
    let camera = Camera {
        yaw: 0.11,
        tilt: 1.04,
        zoom: 1.15,
        ..Default::default()
    };
    let mut scene = Document::mechanism_bank()?;
    scene.save_orientation(camera);
    let bytes = scene.bytes()?;
    let dir = std::env::var_os("KINETRA_BENCH_IMAGES");
    if let Some(dir) = &dir {
        std::fs::create_dir_all(dir)?;
        std::fs::write(Path::new(dir).join("mechanism-bank.sldrcad"), &bytes)?;
    }
    let scene = File::restore(serde_json::from_slice(&bytes)?)?;
    println!(
        "BANK parts={} triangles={} moving_triangles={}",
        scene.parts.len(),
        scene
            .parts
            .iter()
            .map(|p| p.mesh.triangles.len())
            .sum::<usize>(),
        scene
            .parts
            .iter()
            .filter(|p| !p.spec.component.fixed)
            .map(|p| p.mesh.triangles.len())
            .sum::<usize>()
    );
    assert_eq!(scene.parts.len(), 100);
    let mut reference = vec![];
    let repeats = std::env::var("KINETRA_BANK_REPEATS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(1);
    for pass in 0..repeats {
        for all in [pass % 2 != 0, pass % 2 == 0] {
            let mut w = Workbench::new(1, 100, SIZE);
            w.editor.load_placed_sample()?;
            w.editor.path = "Связанные механизмы.sldrcad".into();
            w.editor.doc = scene.clone();
            w.editor.doc.views.mechanism.all = all;
            w.editor.enable_gpu(&state);
            w.editor.camera = camera;
            for _ in 0..3 {
                draw(&mut w, &state, &screen, vec![]);
            }
            let r = w.editor.nav.scene_frame.unwrap().0;
            let path = w.editor.bench_steps(r, 0, 35);
            let frame = |w: &mut Workbench, event| {
                let t = Instant::now();
                let ui = draw(w, &state, &screen, vec![event]);
                [t.elapsed().as_secs_f64() * 1000., ui]
            };
            frame(&mut w, Event::PointerMoved(path[0]));
            let press = frame(&mut w, button(path[0], true))[0];
            assert!(
                w.editor.dragging_joint(),
                "handle {:?} scene {r:?}: {}",
                path[0],
                w.editor.message
            );
            let mut times = vec![];
            for i in 1..=35 {
                let pair = frame(&mut w, Event::PointerMoved(path[i]));
                let d = &w.editor.doc;
                let angle = d.bench_coordinates()[0];
                assert!(
                    (angle - (i as f64 * 0.055).to_degrees()).abs() < 0.01,
                    "frame {i} angle {angle}: {}",
                    w.editor.message
                );
                d.verify_bank(angle);
                let poses = d
                    .parts
                    .iter()
                    .map(|p| p.spec.component.pose)
                    .collect::<Vec<_>>();
                assert_eq!(
                    poses
                        .iter()
                        .zip(&scene.parts)
                        .filter(|(a, b)| **a != b.spec.component.pose)
                        .count(),
                    55
                );
                if pass == 0 && !all {
                    reference.push(poses);
                } else {
                    assert!(poses == reference[i - 1]);
                }
                if i > 5 {
                    times.push(pair);
                }
                if matches!(i, 1 | 6 | 20 | 35) {
                    let gpu = &w.editor.gpu.as_ref().unwrap().stats;
                    println!(
                        "FRAME all={all} i={i} ms={:.3} ui={:.3} update={} reuse={} meshes={}",
                        pair[0], pair[1], gpu.instances, gpu.reused, gpu.meshes
                    );
                }
            }
            let release = frame(&mut w, button(path[35], false))[0];
            assert!(!w.editor.dragging_joint());
            assert!(
                w.editor
                    .doc
                    .parts
                    .iter()
                    .zip(&reference[34])
                    .all(|(p, q)| p.spec.component.pose == *q)
            );
            let [total, ui] = [0, 1].map(|j| {
                times.sort_by(|a, b| a[j].total_cmp(&b[j]));
                (times[14][j] + times[15][j]) / 2.
            });
            times.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let slow = times.iter().filter(|a| a[0] > 1000. / 60.).count();
            println!(
                "RESULT pass={pass} all={all} median={total:.3} p95={:.3} max={:.3} slow={slow} ui={ui:.3} press={press:.3} release={release:.3}",
                times[28][0], times[29][0]
            );
            if let Some(dir) = &dir
                && all
                && pass == 0
            {
                pixels(&state, &screen).save(Path::new(dir).join("mechanism-bank.png"))?;
            }
            let path = w.editor.bench_steps(r, 0, 8);
            frame(&mut w, Event::PointerMoved(path[0]));
            frame(&mut w, button(path[0], true));
            assert!(w.editor.dragging_joint());
            let stop = frame(&mut w, Event::PointerMoved(path[8]))[0];
            let angle = w.editor.doc.bench_coordinates()[0];
            println!(
                "STOP all={all} angle={angle:.3} ms={stop:.3} {}",
                w.editor.message
            );
            assert_eq!(w.editor.message.contains("Контакт"), all);
            assert!(
                (angle - (if all { 35.0_f64 } else { 43.0_f64 } * 0.055).to_degrees()).abs() < 0.01
            );
            w.editor.doc.verify_bank(angle);
            frame(&mut w, button(path[8], false));
        }
    }
    Ok(())
}
