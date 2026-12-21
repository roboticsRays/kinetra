use super::*;
mod acceptance;
mod cases;
mod dpi;
mod exchange_tests;
mod geometry;
mod workflow;

use super::samples::{add, sketch};
fn rewind(d: &mut Draft, redo: bool) {
    d.rewind(redo);
    d.sync_studio();
    d.track(false);
}
#[test]
fn p0_lost_region_blocks_build_and_undo_restores_it() {
    let mut d = sketch();
    d.spec.depth = 10.;
    add(
        &mut d,
        "circle.center",
        json!({"center":[10,10],"radius":5}),
    );
    add(
        &mut d,
        "circle.center",
        json!({"center":[60,10],"radius":10}),
    );
    let v = d.spec.make().unwrap().volume;
    assert!((v - 250. * std::f64::consts::PI).abs() < 1e-5);
    let mut reversed = d.studio.as_ref().unwrap().scene.profiles.clone();
    reversed.reverse();
    let idx = d.spec.book.as_ref().unwrap().resolve(&reversed).unwrap()[0];
    assert!((reversed[idx].area - 25. * std::f64::consts::PI).abs() < 1e-6);
    add(&mut d, "delete", json!({"entities":["c1"]}));
    assert!(
        d.spec.make().is_err(),
        "selected region silently substituted"
    );
    rewind(&mut d, false);
    assert!((d.spec.make().unwrap().volume - v).abs() < 1e-5);
    rewind(&mut d, true);
    assert!(d.spec.make().is_err());
    let a = d.studio.as_ref().unwrap();
    d.spec.book.as_mut().unwrap().select_region(&a.scene, 0);
    assert!((d.spec.make().unwrap().volume - 1000. * std::f64::consts::PI).abs() < 1e-5);
}
#[test]
fn p0_face_material_mode_is_undoable() {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    e.edit(None, Tool::Rect);
    let d = e.draft.as_mut().unwrap();
    d.spec.depth = 10.;
    d.add([-20., -20.]);
    d.add([20., 20.]);
    e.commit();
    let m = &e.doc.parts[0].mesh;
    e.face = m
        .tri_face
        .iter()
        .filter_map(|&id| Support::pick(m, id).ok())
        .find(|s| s.frame[2][2] > 0.999);
    e.start_face(false, Tool::Circle);
    let d = e.draft.as_mut().unwrap();
    d.spec.depth = 2.;
    d.studio_start();
    d.track(false);
    add(d, "circle.center", json!({"center":[0,0],"radius":5}));
    d.on_face.as_mut().unwrap().cut = true;
    d.track(false);
    rewind(d, false);
    assert!(!d.on_face.as_ref().unwrap().cut && d.closed);
    let vol = |e: &Editor| {
        e.result_spec(e.draft.as_ref().unwrap())
            .make()
            .unwrap()
            .volume
    };
    let boss = 50. * std::f64::consts::PI;
    assert!((vol(&e) - 16000. - boss).abs() < 1e-4);
    let d = e.draft.as_mut().unwrap();
    rewind(d, false);
    assert!(!d.closed);
    rewind(d, true);
    rewind(d, true);
    assert!((vol(&e) - 16000. + boss).abs() < 1e-4);
    e.commit();
    e.travel(false);
    assert!((e.doc.parts[0].volume - 16000.).abs() < 1e-4);
}
#[test]
fn p0_export_excludes_centerline() {
    let mut d = sketch();
    add(
        &mut d,
        "line",
        json!({"points":[[0,10],[25,10]],"construction":true}),
    );
    add(&mut d, "line", json!({"points":[[12,1],[12,17]]}));
    add(&mut d, "centerline", json!({"curves":["l2"],"value":true}));
    add(
        &mut d,
        "circle.center",
        json!({"center":[10,10],"radius":6}),
    );
    let a = d.studio.as_mut().unwrap();
    for ext in ["dxf", "svg"] {
        let file = std::env::temp_dir().join(format!(
            "solidarcad-axis-{}-{}.{ext}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        a.filename = file.to_string_lossy().to_string();
        a.export().unwrap();
        let data = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        if ext == "dxf" {
            let codes: Vec<_> = data.lines().map(str::trim).collect();
            assert_eq!(
                codes
                    .chunks_exact(2)
                    .filter(|pair| pair[0] == "0" && pair[1] == "CIRCLE")
                    .count(),
                1
            );
            assert!(!codes.chunks_exact(2).any(|p| p == ["0", "LINE"]));
        } else {
            assert_eq!(data.matches("<path ").count(), 1);
            assert!(data.contains("A6 6"));
        }
    }
}
