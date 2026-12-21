use super::*;
use solidarcad_firmware::{Part as Device,Simulation,compile};

fn scene()->Scene {
    Scene::decode(include_str!("../../../../../../examples/DriveBot/DriveBot.sldrcircuit")).unwrap()
}

#[test]
fn assigned_models_survive_reordering_removal_and_offline_reopen()->Result<()>{
    let root=tempfile::tempdir()?;
    let file=root.path().join("TT-6V-481-200RP Motor.stp");
    let (body,_)=solidarcad_step::extrude("XY",&[[0.,0.],[8.,0.],[8.,4.],[0.,4.]],false,0.,10.)?;
    std::fs::write(&file,solidarcad_step::step(&body)?)?;
    assert_eq!(candidate(root.path(),"tt"),Some(file.clone()));
    assert_eq!(candidate(root.path(),"n20"),None);
    let mut scene=scene();
    let mut doc=Document::default();
    let imports=Imports::from([("tt".into(),Model::import(&file)?)]);
    let report=sync(&mut doc,&mut scene,"demo.sldrcad".into(),imports.clone(),false)?;
    assert!(report.contains("led"));
    assert_eq!(doc.views.modules.mounts.len(),2);
    assert_eq!(doc.views.modules.models.len(),1);
    let id=scene.parts[2].device.unwrap();
    doc.views.modules.mounts[1].xyz=[22.,33.,1.];
    sync(&mut doc,&mut scene,"demo.sldrcad".into(),imports,false)?;
    assert_eq!(doc.views.modules.mounts.len(),2);
    scene.remove(2);
    sync(&mut doc,&mut scene,"demo.sldrcad".into(),Imports::new(),true)?;
    assert_eq!(doc.views.modules.mounts.len(),1);
    assert_eq!(doc.views.modules.mounts[0].device,id);
    assert_eq!(doc.views.modules.mounts[0].xyz,[22.,33.,1.]);
    let data=doc.bytes()?;
    drop(root);
    let reopened=File::restore(serde_json::from_slice(&data)?)?;
    assert_eq!(reopened.views.modules.meshes(None).len(),1);
    assert_eq!(reopened.file_format(),"solidarcad.sketch/45");
    Ok(())
}

#[test]
fn invalid_local_step_does_not_change_assembly()->Result<()> {
    let dir=tempfile::tempdir()?;
    let invalid=dir.path().join("N20.STEP");
    std::fs::write(&invalid,b"not a model")?;
    assert!(Model::import(&invalid).is_err());
    let mut doc=Document::default();
    let bytes=doc.bytes()?;
    let mut s=Scene::default();
    s.parts.push(Device::new(Kind::N20,[0.,0.]));
    assert!(sync(&mut doc,&mut s,"no.sldrcad".into(),Imports::new(),false).is_err());
    assert_eq!(bytes,doc.bytes()?);
    Ok(())
}

#[test]
fn simulation_and_link_dialog_render_in_small_windows()->Result<()> {
    let mut e=Editor::new(Studio::new(build(Plate::SAMPLE)?));
    let ctx=Context::default();
    e.code.open_sketch("DriveBot",include_str!("../../../../../../examples/DriveBot/DriveBot.ino"),scene());
    e.code.view=LayoutMode::Simulation;
    for link in [false,true]{
        e.code.request_link=link;
        let output=ctx.run(RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,vec2(1024.,680.))),..Default::default()},|ctx|e.code_workspace(ctx));
        assert!(!output.shapes.is_empty());
    }
    assert!(e.code.binding.is_some());
    Ok(())
}

#[test]
#[ignore="runs against the user's local STEP library"]
fn drive_bot_local_assembly()->Result<()>{
    let base=Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut scene=scene();
    let mut doc=Document::default();
    let mut imports=Imports::new();
    for (_,kind) in devices(&scene){
        if !imports.contains_key(kind) && let Some(file)=candidate(&base.join("steps"),kind){
            imports.insert(kind.into(), Model::import(&file)?);
        }
    }
    let report=sync(&mut doc,&mut scene,"DriveBot.sldrcad".into(),imports,false)?;
    eprintln!("{report}");
    assert!(doc.views.modules.mounts.len()>=4);
    let bytes=doc.bytes()?;
    let restored=File::restore(serde_json::from_slice(&bytes)?)?;
    let mut sim=Simulation::new(compile(include_str!("../../../../../../examples/DriveBot/DriveBot.ino"))?,&scene)?;
    sim.advance(&scene,380)?;
    let modules=restored.views.modules.meshes(Some((&scene,&sim)));
    assert!(modules.len()>10);
    let parts=modules.iter().map(|(m,_)|(m,false)).collect::<Vec<_>>();
    let finishes=modules.iter().map(|(_,f)|f.clone()).collect::<Vec<_>>();
    let (img,_)=view::scene_finished(&parts,Camera::default(),[1100,680],None,None,None,&finishes);
    let rgb:Vec<_>=img.pixels.into_iter().flat_map(|p|if p==Color32::TRANSPARENT{[242,246,251]}else{[p.r(),p.g(),p.b()]}).collect();
    image::save_buffer(base.join("tmp/drivebot-view.png"),&rgb,1100,680,image::ColorType::Rgb8)?;
    eprintln!("{} bytes, {} displayed bodies",bytes.len(),parts.len());
    Ok(())
}
