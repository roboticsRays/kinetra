use super::*;
use solidarcad_firmware::{Part as Device, Simulation, compile};

fn scene() -> Scene {
    Scene::decode(include_str!(
        "../../../../../../examples/DriveBot/DriveBot.sldrcircuit"
    ))
    .unwrap()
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
    e.code.view = LayoutMode::Simulation;
    for link in [false, true] {
        e.code.request_link = link;
        let output = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 680.))),
                ..Default::default()
            },
            |ctx| e.code_workspace(ctx),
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
