use super::*;
use solidarcad_firmware::{Part as Device, Simulation, compile};

fn scene() -> Scene {
    Scene::decode(include_str!(
        "../../../../../../examples/DriveBot/DriveBot.sldrcircuit"
    ))
    .unwrap()
}

#[test]
fn sonar_rover_pose_and_echo() -> Result<()> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/SonarRover/project.sldrproj");
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    e.open_simulation(path.to_str());
    let (mut doc, mut s, _) = e.stage_document()?;
    let original = Scene::decode(include_str!(
        "../../../../../../examples/SonarRover/Arduino/SonarRover.sldrcircuit"
    ))?;
    let mut read = |doc: &Document| -> Result<_> {
        let foot = rover::Footprint::measure(doc, &s).unwrap();
        assert!(foot.configure(&mut s.world));
        let mut sim = Simulation::new(compile(&e.code.files[e.code.active].text)?, &s)?;
        sim.advance(&s, 35)?;
        Ok((sim.serial.trim().parse::<i32>()?, s.world.clone()))
    };
    let (value, world) = read(&doc)?;
    assert_eq!(world, original.world);
    assert_eq!(value, 270);
    doc.views.modules.mounts.reverse();
    let i = doc
        .views
        .modules
        .mounts
        .iter()
        .position(|m| m.device == 4)
        .unwrap();
    doc.views.modules.mounts[i].xyz[1] -= 40.;
    assert_eq!(read(&doc)?.0, 310);
    doc.views.modules.mounts[i].xyz[1] += 40.;
    doc.views.modules.mounts[i].degrees[2] = 90.;
    assert_eq!(read(&doc)?.0, 162);
    doc.views.modules.mounts[i].degrees[2] = 0.;
    doc.views.modules.mounts[i].xyz[2] = 200.;
    assert_eq!(read(&doc)?.0, 0);
    Ok(())
}

#[test]
fn line_rover_optics_follow_cad() -> Result<()> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/LineRover/project.sldrproj");
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    e.open_simulation(path.to_str());
    let (mut doc, mut s, _) = e.stage_document()?;
    let original = Scene::decode(include_str!(
        "../../../../../../examples/LineRover/Arduino/LineRover.sldrcircuit"
    ))?;
    let mut read = |doc: &Document| -> Result<_> {
        let foot = rover::Footprint::measure(doc, &s).unwrap();
        assert!(foot.configure(&mut s.world));
        let signals = solidarcad_firmware::inspect(&s)?;
        Ok((
            [14, 15].map(|i| signals.at(solidarcad_firmware::Pin(0, i)).unwrap()),
            s.world.clone(),
        ))
    };
    let (initial, world) = read(&doc)?;
    assert_eq!(world, original.world);
    assert_eq!(initial, [512, 512]);
    doc.views.modules.mounts.reverse();
    let i = doc
        .views
        .modules
        .mounts
        .iter()
        .position(|m| m.device == 4)
        .unwrap();
    doc.views.modules.mounts[i].xyz[0] = 0.;
    assert_eq!(read(&doc)?.0, [1023, 512]);
    doc.views.modules.mounts[i].xyz[0] = -20.;
    assert_eq!(read(&doc)?.0, [0, 512]);
    doc.views.modules.mounts[i].xyz[0] = -10.;
    doc.views.modules.mounts[i].degrees[2] = -90.;
    assert_eq!(read(&doc)?.0, [1023, 512]);
    doc.views.modules.mounts[i].degrees[2] = 0.;
    doc.views.modules.mounts[i].degrees[1] = -45.;
    assert!(read(&doc)?.0[0] > 800);
    doc.views.modules.mounts[i].degrees[1] = 180.;
    assert_eq!(read(&doc)?.0, [0, 512]);
    doc.views.modules.mounts[i].degrees[1] = 0.;
    doc.views.modules.mounts[i].xyz[2] = 20.;
    assert_eq!(read(&doc)?.0, [0, 512]);
    Ok(())
}

#[test]
fn rover_cad_contact_and_world_pose() -> Result<()> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/TTRover/project.sldrproj");
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    let sample = examples::assembly(examples::ROVER)?;
    assert_eq!(sample.parts.len(), 10);
    e.open_simulation(path.to_str());
    assert!(e.is_assembly(), "{}", e.message);
    let (mut doc, s, _) = e.stage_document()?;
    let foot = rover::Footprint::measure(&doc, &s).unwrap();
    let mut w = s.world.clone();
    assert!(foot.configure(&mut w));
    assert_eq!(w, s.world);
    let mut sim = Simulation::new(compile(&e.code.files[e.code.active].text)?, &s)?;
    sim.advance(&s, 4255)?;
    let pose = foot.pose(&sim.robot);
    let forward = pose.dir([0., 1., 0.]);
    assert!(forward[1] < -0.999);
    for x in [-71., 71.] {
        let p = pose.point([x, 0., 0.]);
        assert!(p[2].abs() < 0.01 && (p[0] - 501. + x).abs() < 2.);
    }
    doc.views.modules.mounts[0].xyz[2] += 8.;
    doc.solve()?;
    let lifted = rover::Footprint::measure(&doc, &s).unwrap();
    assert_eq!(lifted.wheels[0].gap, 8.);
    assert!(lifted.wheels[1].touches());
    Ok(())
}

#[test]
fn shaft_wheel_reverses_with_the_sketch() -> Result<()> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/TTWheel/project.sldrproj");
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    let sample = examples::wheel_assembly()?;
    assert_eq!(sample.parts.len(), 3);
    e.open_simulation(path.to_str());
    assert!(e.is_assembly(), "{}", e.message);
    let (doc, scene, changed) = e.stage_document()?;
    assert!(!changed);
    let saved = doc.bytes()?;
    let reopened = File::restore(serde_json::from_slice(&saved)?)?;
    let rack = &reopened.views.modules;
    let m = &rack.mounts[0];
    let drive = drive::Form::for_part(&reopened, 1, m).build(&reopened, m, Some(&scene))?;
    for (a, b) in drive.relative.t.into_iter().zip(rack.drives[0].relative.t) {
        assert!((a - b).abs() < 0.001, "{a} {b}");
    }
    let mut sim = Simulation::new(compile(&e.code.files[e.code.active].text)?, &scene)?;
    let mut first = 0.;
    for step in 1..=16 {
        sim.advance(&scene, 500)?;
        let rpm = sim.motors[1].rpm;
        if step == 2 {
            first = rpm;
            assert!(first.abs() > 1.);
        }
        if step == 7 {
            assert_eq!(rpm, 0.);
        }
        if step == 10 {
            assert!(rpm * first < 0.);
        }
        let frames = doc.driven_meshes(Some((&scene, &sim)));
        assert!(frames[0].is_none());
        let (sin, cos) = (sim.motors[1].angle as f64).sin_cos();
        for i in [1, 2] {
            let mesh = frames[i].as_ref().unwrap_or(&doc.parts[i].mesh);
            for (p, q) in mesh.positions.iter().zip(&doc.parts[i].mesh.positions) {
                let (x, y) = (q.x - 37., q.y - 3.75);
                assert!((p.x - 37. - x * cos + y * sin).abs() < 1e-5);
                assert!((p.y - 3.75 - y * cos - x * sin).abs() < 1e-5);
                assert!((p.z - q.z).abs() < 1e-5);
            }
        }
    }
    assert_eq!(saved, doc.bytes()?);
    Ok(())
}

#[test]
fn shaft_alignment_uses_the_selected_bore_and_shoulder() -> Result<()> {
    let doc = examples::wheel_assembly()?;
    let motor = &doc.views.modules.mounts[0];
    assert!(
        drive::Form::for_part(&doc, 0, motor)
            .build(&doc, motor, None)
            .is_err()
    );
    assert!(
        drive::Form::for_part(&doc, 2, motor)
            .build(&doc, motor, None)
            .is_err()
    );
    let mut form = drive::Form::for_part(&doc, 1, motor);
    let wheel = &doc.parts[1];
    let (face, center) = wheel
        .local()
        .tri_face
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .find_map(|face| {
            let (p, _) = wheel.shaft_face(face).ok()?;
            (p[0].hypot(p[1]) > 15.).then_some((face, p))
        })
        .ok_or("Не найдена цилиндрическая стенка отверстия")?;
    form.fit.face = Some(face);
    form.fit.phase = 37.;
    form.fit.offset = -2.;
    for (negative, flip) in [(false, true), (true, false)] {
        form.fit.negative = negative;
        form.fit.flip = flip;
        let pose = form.build(&doc, motor, None)?.relative;
        let axis = pose.point(center);
        assert!(axis[0].abs() < 1e-5 && (axis[1] - 11.75).abs() < 1e-5);
        let z = [0., 12.].map(|z| pose.point([0., 0., z])[2]);
        let shoulder = if negative {
            z[0].max(z[1])
        } else {
            z[0].min(z[1])
        };
        assert!((shoulder - if negative { 22. } else { 28. }).abs() < 1e-5);
    }
    Ok(())
}

#[test]
fn shaft_example_merges_without_replacing_existing_parts() -> Result<()> {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ServoBench/project.sldrproj");
    e.open_simulation(path.to_str());
    let mut doc = e.doc.clone();
    let before = doc.parts.clone();
    let mut link = AssemblyLink {
        id: doc.views.modules.mounts[0].circuit,
        path: examples::WHEEL.into(),
    };
    Editor::add_sample(&mut doc, &mut link)?;
    assert_eq!(doc.parts.len(), before.len() + 3);
    for (p, q) in before.iter().zip(&doc.parts) {
        assert!(p.spec == q.spec);
    }
    let wheel = before.len() + 1;
    assert_eq!(
        doc.views.modules.drives[0].part,
        doc.parts[wheel].spec.model_id
    );
    assert_ne!(link.id, doc.views.modules.mounts[0].circuit);
    assert_eq!(
        doc.parts[wheel + 1].spec.component.mates[0].rigid_target(),
        Some(wheel)
    );
    assert!(doc.parts[wheel].spec.component.pose.t[0] > 100.);
    let mut restored = File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
    assert!(restored.views.modules.has_drives());
    restored
        .views
        .modules
        .mounts
        .retain(|m| m.circuit != link.id);
    restored.prune_drives();
    assert!(!restored.views.modules.has_drives());
    Ok(())
}

#[test]
fn shaft_servo_follows_placement_and_detaches() -> Result<()> {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ServoBench/project.sldrproj");
    e.open_simulation(path.to_str());
    let (mut doc, scene, _) = e.stage_document()?;
    let m = &doc.views.modules.mounts[1];
    let mut form = drive::Form::for_part(&doc, 1, m);
    form.keep = true;
    let d = form.build(&doc, m, Some(&scene))?;
    let old = doc.parts[1].spec.component.pose;
    doc.views.modules.set_drive(d);
    doc.solve()?;
    assert!(doc.parts[1].spec.component.pose == old);
    let m = &mut doc.views.modules.mounts[1];
    m.xyz[0] += 10.;
    m.degrees = [45., 90., 60.];
    doc.solve()?;
    assert!(doc.parts[1].spec.component.pose != old);
    let mut sim = Simulation::new(compile(&e.code.files[e.code.active].text)?, &scene)?;
    sim.angles[0] = 90.;
    let bodies = doc.driven_meshes(Some((&scene, &sim)));
    assert!(bodies[0].is_none());
    assert_ne!(
        bodies[1].as_ref().unwrap().positions,
        doc.parts[1].mesh.positions
    );
    doc.views.modules.drives.clear();
    assert!(
        doc.driven_meshes(Some((&scene, &sim)))
            .iter()
            .all(Option::is_none)
    );
    Ok(())
}

#[test]
fn electronics_reconcile_offline_and_run() -> Result<()> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ServoBench/project.sldrproj");
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    e.open_simulation(path.to_str());
    assert!(e.is_assembly(), "{}", e.message);
    assert_eq!(e.doc.parts.len(), 2);
    let (doc, mut scene, _) = e.stage_document()?;
    assert_eq!(doc.views.modules.mounts.len(), 4);
    let mut sim = Simulation::new(compile(&e.code.files[e.code.active].text)?, &scene)?;
    sim.advance(&scene, 500)?;
    let first = doc.views.modules.meshes(Some((&scene, &sim)));
    let rotor = doc
        .views
        .modules
        .piece_owners()
        .iter()
        .position(|&i| i == 1)
        .unwrap();
    assert_eq!(first.iter().filter(|p| p.2.is_some()).count(), 2);
    for _ in 0..6 {
        sim.advance(&scene, 500)?;
    }
    let second = doc.views.modules.meshes(Some((&scene, &sim)));
    assert!(second.iter().all(|p| p.2.is_none()));
    assert_ne!(first[rotor].0.positions, second[rotor].0.positions);
    assert_eq!(first[rotor + 1].0.positions, second[rotor + 1].0.positions);
    let mut doc = doc;
    let m = &mut doc.views.modules.mounts[1];
    m.xyz = [0.1, 10.5, 50.2];
    m.degrees = [37., 20., 90.];
    let placed = m.clone();
    scene.remove(2);
    let mut strip = Device::new(Kind::Ws2812b, [20., -100.]);
    strip.value = 17;
    scene.parts.push(strip);
    reconcile(
        &mut doc,
        &mut scene,
        folder::ASSEMBLY.into(),
        Imports::new(),
        true,
        true,
    )?;
    let restored = File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
    let rack = &restored.views.modules;
    assert_eq!(rack.mounts.len(), 4);
    assert!(rack.mounts.contains(&placed));
    assert!(!rack.mounts.iter().any(|m| m.kind == "led"));
    let strip = rack.mounts.iter().find(|m| m.kind == "ws2812b").unwrap();
    assert_eq!(
        rack.models[&strip.model]
            .geometry()?
            .pieces
            .iter()
            .filter(|p| p.name == "Линза")
            .count(),
        17
    );
    Ok(())
}

#[test]
fn electronics_preview_does_not_change_documents() -> Result<()> {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    e.open_arduino(None);
    e.code.open_sketch(
        "DriveBot",
        include_str!("../../../../../../examples/DriveBot/DriveBot.ino"),
        scene(),
    );
    let original = e.doc.bytes()?;
    let (preview, linked, changed) = e.stage_document()?;
    assert!(changed);
    assert_eq!(preview.views.modules.mounts.len(), linked.parts.len() + 1);
    assert_eq!(e.doc.bytes()?, original);
    assert_eq!(
        e.code.files[e.code.active].lab.as_ref().unwrap().scene,
        scene()
    );
    e.place_circuit()?;
    let bytes = e.doc.bytes()?;
    e.place_circuit()?;
    assert_eq!(bytes, e.doc.bytes()?);
    assert!(!e.stage_document()?.2);
    Ok(())
}

#[test]
fn assigned_models_survive_reordering_removal_and_offline_reopen() -> Result<()> {
    let root = tempfile::tempdir()?;
    let file = root.path().join("TT-6V-481-200RP Motor.stp");
    let (body, _) = solidarcad_step::extrude(
        "XY",
        &[[0., 0.], [8., 0.], [8., 4.], [0., 4.]],
        false,
        0.,
        10.,
    )?;
    std::fs::write(&file, solidarcad_step::step(&body)?)?;
    assert_eq!(candidate(root.path(), "tt"), Some(file.clone()));
    assert_eq!(candidate(root.path(), "n20"), None);
    let mut scene = scene();
    let mut doc = Document::default();
    let imports = Imports::from([("tt".into(), Model::import(&file)?)]);
    let report = sync(
        &mut doc,
        &mut scene,
        "demo.sldrcad".into(),
        imports.clone(),
        false,
    )?;
    assert!(report.contains("LED1"));
    assert_eq!(doc.views.modules.mounts.len(), 2);
    assert_eq!(doc.views.modules.models.len(), 1);
    let id = scene.parts[2].device.unwrap();
    doc.views.modules.mounts[1].xyz = [22., 33., 1.];
    sync(&mut doc, &mut scene, "demo.sldrcad".into(), imports, false)?;
    assert_eq!(doc.views.modules.mounts.len(), 2);
    scene.remove(2);
    sync(
        &mut doc,
        &mut scene,
        "demo.sldrcad".into(),
        Imports::new(),
        true,
    )?;
    assert_eq!(doc.views.modules.mounts.len(), 1);
    assert_eq!(doc.views.modules.mounts[0].device, id);
    assert_eq!(doc.views.modules.mounts[0].xyz, [22., 33., 1.]);
    let data = doc.bytes()?;
    drop(root);
    let reopened = File::restore(serde_json::from_slice(&data)?)?;
    assert_eq!(reopened.views.modules.meshes(None).len(), 1);
    assert_eq!(reopened.file_format(), "solidarcad.sketch/45");
    Ok(())
}

#[test]
fn import_into_inactive_tab_save_all_and_reopen() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let file = root.join("TT.stp");
    let (body, _) = solidarcad_step::extrude(
        "XY",
        &[[0., 0.], [8., 0.], [8., 4.], [0., 4.]],
        false,
        0.,
        10.,
    )?;
    std::fs::write(&file, solidarcad_step::step(&body)?)?;
    let blank = Document::default().bytes()?;
    let assembly = root.join(folder::ASSEMBLY);
    std::fs::write(&assembly, &blank)?;
    let part = root.join("Колесо.sldrcad");
    std::fs::write(&part, &blank)?;
    std::fs::write(
        root.join("project.sldrproj"),
        serde_json::to_vec_pretty(
            &serde_json::json!({"format":"solidarcad.project/1","assembly":folder::ASSEMBLY}),
        )?,
    )?;
    std::fs::create_dir(root.join("Arduino"))?;
    std::fs::write(
        root.join("Arduino/DriveBot.ino"),
        include_str!("../../../../../../examples/DriveBot/DriveBot.ino"),
    )?;
    std::fs::write(root.join("Arduino/DriveBot.sldrcircuit"), scene().encode()?)?;
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    e.open_arduino(Some(&part.display().to_string()));
    assert!(e.folder.is_some(), "{}", e.message);
    let dialog = Dialog::new(&e, &scene());
    assert!(same(Path::new(&dialog.target.path), &assembly));
    e.apply_link(
        &dialog,
        Imports::from([("tt".into(), Model::import(&file)?)]),
    )?;
    assert!(same(Path::new(&e.path), &assembly));
    assert!(e.project.dirty);
    assert_eq!(e.doc.views.modules.mounts.len(), 2);
    assert_eq!(std::fs::read(&assembly)?, blank);
    assert!(e.save_all_ui(), "{}", e.message);
    assert_eq!(std::fs::read(&part)?, blank);
    let disk = Scene::decode(&std::fs::read_to_string(
        root.join("Arduino/DriveBot.sldrcircuit"),
    )?)?;
    assert_eq!(disk.assembly.as_ref().unwrap().path, folder::ASSEMBLY);
    let mut reopened = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    reopened.open_simulation(Some(&root.join("project.sldrproj").display().to_string()));
    assert_eq!(reopened.doc.views.modules.mounts.len(), 2);
    let ctx = Context::default();
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            reopened.module_controls(ui);
            reopened.scene_content(ui, false);
        });
    });
    assert_eq!(reopened.doc.views.modules.meshes(None).len(), 2);
    Ok(())
}

#[test]
fn invalid_local_step_does_not_change_assembly() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let invalid = dir.path().join("N20.STEP");
    std::fs::write(&invalid, b"not a model")?;
    assert!(Model::import(&invalid).is_err());
    let mut doc = Document::default();
    let bytes = doc.bytes()?;
    let mut s = Scene::default();
    s.parts.push(Device::new(Kind::N20, [0., 0.]));
    assert!(sync(&mut doc, &mut s, "no.sldrcad".into(), Imports::new(), false).is_err());
    assert_eq!(bytes, doc.bytes()?);
    Ok(())
}

#[test]
fn simulation_and_link_dialog_render_in_small_windows() -> Result<()> {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    let ctx = Context::default();
    e.code.open_sketch(
        "DriveBot",
        include_str!("../../../../../../examples/DriveBot/DriveBot.ino"),
        scene(),
    );
    e.navigate(WorkspaceMode::Sim);
    for link in [false, true] {
        e.code.request_link = link;
        let output = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 680.))),
                ..Default::default()
            },
            |ctx| {
                if link {
                    e.code_workspace(ctx)
                } else {
                    e.simulation_workspace(ctx)
                }
            },
        );
        assert!(!output.shapes.is_empty());
    }
    assert!(e.code.binding.is_some());
    Ok(())
}

#[test]
#[ignore = "runs against the user's local STEP library"]
fn drive_bot_local_assembly() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut scene = scene();
    let mut doc = Document::default();
    let mut imports = Imports::new();
    for (_, kind) in devices(&scene) {
        if !imports.contains_key(kind)
            && let Some(file) = candidate(&base.join("steps"), kind)
        {
            imports.insert(kind.into(), Model::import(&file)?);
        }
    }
    let report = sync(
        &mut doc,
        &mut scene,
        folder::ASSEMBLY.into(),
        imports,
        false,
    )?;
    eprintln!("{report}");
    assert!(doc.views.modules.mounts.len() >= 4);
    for m in &mut doc.views.modules.mounts {
        let x = if Some(m.device) == scene.parts[1].device {
            -48.
        } else {
            48.
        };
        m.xyz = match m.kind.as_str() {
            "uno" => [0., 15., 12.],
            "l298n" => [0., 64., 17.],
            "tt" => [x, 35., 12.],
            _ => continue,
        };
        m.degrees[0] = 90.;
    }
    scene.world.chassis.as_mut().unwrap().blocks =
        vec![[815., 168., 55., 208.], [188., 450., 142., 50.]];
    let bytes = doc.bytes()?;
    let root = base.join("tmp/drivebot-demo");
    let dir = root.join("Arduino");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        root.join("project.sldrproj"),
        serde_json::to_vec_pretty(
            &serde_json::json!({"format":"solidarcad.project/1","assembly":folder::ASSEMBLY}),
        )?,
    )?;
    std::fs::write(root.join(folder::ASSEMBLY), &bytes)?;
    std::fs::write(
        dir.join("DriveBot.ino"),
        include_str!("../../../../../../examples/DriveBot/DriveBot.ino"),
    )?;
    std::fs::write(dir.join("DriveBot.sldrcircuit"), scene.encode()?)?;
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    e.open_simulation(Some(&root.join("project.sldrproj").display().to_string()));
    assert!(e.folder.is_some(), "{}", e.message);
    assert!(
        e.code.files[e.code.active].path.ends_with("DriveBot.ino"),
        "{}",
        e.code.files[e.code.active].path
    );
    assert!(same(&target(&e, &scene), &root.join(folder::ASSEMBLY)));
    let restored = File::restore(serde_json::from_slice(&bytes)?)?;
    let mut sim = Simulation::new(
        compile(include_str!(
            "../../../../../../examples/DriveBot/DriveBot.ino"
        ))?,
        &scene,
    )?;
    sim.advance(&scene, 380)?;
    let modules = restored.views.modules.meshes(Some((&scene, &sim)));
    assert!(modules.len() > 10);
    assert_eq!(scene.parts[1].shaft, Some((1, 0)));
    let stationary = restored.views.modules.meshes(None);
    let before = &stationary[stationary.len() - 1].0.positions;
    let after = &modules[modules.len() - 1].0.positions;
    let moving = before
        .iter()
        .zip(after)
        .filter(|(p, q)| p.x != q.x || p.y != q.y || p.z != q.z)
        .count();
    eprintln!("TT · {moving} of {} vertices moving", before.len());
    assert!(moving > 10 && moving < before.len() / 3);
    assert!(modules.iter().any(|m| m.2.is_some()), "D13");
    let img = simulation::render(
        &restored,
        Camera {
            zoom: 1.55,
            ..Default::default()
        },
        [1100, 680],
        Some((&scene, &sim)),
    );
    let rgb: Vec<_> = img
        .pixels
        .into_iter()
        .flat_map(|p| {
            if p == Color32::TRANSPARENT {
                [242, 246, 251]
            } else {
                [p.r(), p.g(), p.b()]
            }
        })
        .collect();
    image::save_buffer(
        base.join("tmp/drivebot-view.png"),
        &rgb,
        1100,
        680,
        image::ColorType::Rgb8,
    )?;
    eprintln!("{} bytes, {} displayed bodies", bytes.len(), modules.len());
    Ok(())
}
