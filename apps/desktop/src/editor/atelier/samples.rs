//! Example starting documents shared by the desktop and egui checks.
use super::*;
pub(super) fn sketch() -> Draft {
    let mut d = Draft::new(Profile::default(), None);
    d.studio_start();
    d.track(false);
    d
}
pub(super) fn add(d: &mut Draft, k: &str, v: V) {
    d.studio
        .as_mut()
        .unwrap()
        .run(d.spec.book.as_mut().unwrap(), vec![(k.into(), v)])
        .unwrap();
    d.sync_studio();
    d.track(false);
}
fn example(name: &str) -> Document {
    File::load(&format!(
        "{}/../../examples/{name}.sldrcad",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

pub(super) fn setup(index: usize) -> Editor {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    e.navigate(WorkspaceMode::Model);
    e.doc = example(if index == 5 {
        "sketch-history"
    } else {
        "sketch-parameters"
    });
    match index {
        5 => {
            e.project.history = true;
            return e;
        }
        6 | 7 => {
            let mut vars = e.doc.variables.clone();
            vars[0].expression = if index == 6 { "100 mm" } else { "H" }.into();
            e.parameter_panel = Some(vars);
            return e;
        }
        3 | 16 => {
            if index == 3 {
                e.doc = Document::default();
                e.edit(None, Tool::Rect);
                let d = e.draft.as_mut().unwrap();
                d.spec.depth = 10.;
                d.add([-20., -20.]);
                d.add([20., 20.]);
                e.commit();
            }
            let part = &e.doc.parts[0];
            e.face = part
                .local()
                .tri_face
                .iter()
                .filter_map(|&id| Support::pick(part.local(), id).ok())
                .find(|s| s.frame[2][2] > 0.999);
            e.start_face(index == 3, Tool::Poly);
            let d = e.draft.as_mut().unwrap();
            d.spec.depth = 2.;
            d.studio_start();
            d.spec.seed(&e.doc.variables);
            d.sync_studio();
            d.track(false);
            add(d, "circle.center", json!({"center":[0,0],"radius":5}));
            return e;
        }
        10 | 13 | 18 => {
            e.doc = example(match index {
                10 => "sketch-locked",
                13 => "sketch-snaps",
                _ => "sketch-3d",
            });
            e.open_first_sketch();
            let d = e.draft.as_mut().unwrap();
            d.studio_start();
            d.sync_studio();
            let a = d.studio.as_mut().unwrap();
            a.choose(match index {
                10 => "@select",
                13 => "line",
                _ => "line3d",
            });
            a.forms.orbit = index == 18;
            d.fit();
            return e;
        }
        _ => {}
    }
    let mut d = sketch();
    d.spec.seed(&e.doc.variables);
    d.sync_studio();
    d.track(false);
    if matches!(index, 4 | 11 | 12 | 14 | 17 | 22) {
        let count = if index == 22 { 400 } else { 3 };
        let ops = (0..count)
            .map(|i| {
                let x = (i % 20) as f64 * 3. - 28.;
                let y = (i / 20) as f64 * 3. - 28.;
                let pts = if index == 22 {
                    [[x, y], [x + 2., y + 1.]]
                } else {
                    [[-20., i as f64 * 12. - 12.], [20., i as f64 * 12. - 12.]]
                };
                (
                    "line".into(),
                    json!({"points":pts,"connect":false,"infer":false}),
                )
            })
            .collect();
        d.studio
            .as_mut()
            .unwrap()
            .run(d.spec.book.as_mut().unwrap(), ops)
            .unwrap();
        d.sync_studio();
        d.track(false);
    } else if index != 15 {
        d.spec.depth = 10.;
        let radius = match index {
            1 => 5,
            2 => 20,
            19 => 6,
            _ => 15,
        };
        add(
            &mut d,
            "circle.center",
            json!({"center":[0,0],"radius":radius}),
        );
    }
    match index {
        1 => {
            add(
                &mut d,
                "circle.center",
                json!({"center":[30,0],"radius":10}),
            );
            add(&mut d, "delete", json!({"entities":["c1"]}));
        }
        2 => {
            add(&mut d, "circle.center", json!({"center":[0,0],"radius":6}));
        }
        8 | 9 => {
            add(
                &mut d,
                "dimension",
                json!({"entities":["c1"],"type":"diameter","driven":index==8,"text_at":[20,17]}),
            );
            if index == 9 {
                let id = d.studio.as_ref().unwrap().scene.dimension_ids[0].clone();
                add(
                    &mut d,
                    "dimension_tolerance",
                    json!({"dimension":id,"tolerance":{"plus":0.2,"minus":0.1}}),
                );
            }
        }
        11 => add(&mut d, "constraint.horizontal", json!({"line":"l1"})),
        12 => {
            add(
                &mut d,
                "line",
                json!({"points":[[-20,18],[20,18]],"connect":false,"infer":false}),
            );
            add(
                &mut d,
                "construction",
                json!({"curves":["l1"],"value":true}),
            );
            add(&mut d, "centerline", json!({"curves":["l2"],"value":true}));
            add(&mut d, "infinite", json!({"curves":["l3"],"value":true}));
        }
        15 => {
            let a = d.studio.as_mut().unwrap();
            a.choose("@project");
            a.associative = true;
            a.project(&e.doc, 0, None).unwrap();
            a.insert_projection(
                d.spec.book.as_mut().unwrap(),
                (0..a.projections.len()).collect(),
            );
        }
        _ => {}
    }
    let a = d.studio.as_mut().unwrap();
    a.choose(match index {
        1 | 2 => "@region",
        8 | 9 => "dimension",
        11 => "constraint.horizontal",
        15 => "@project",
        17 => "offset",
        19 | 20 => "@files",
        21 => "arc.three_point",
        _ => "@select",
    });
    match index {
        4 => a.picks = vec!["l1".into()],
        8 | 9 => {
            a.dim_stack = true;
            a.picks = a.scene.dimension_ids.clone();
        }
        11 => a.one(
            d.spec.book.as_mut().unwrap(),
            "constraint.horizontal",
            json!({"line":"l1"}),
        ),
        17 => {
            a.picks = vec!["l1".into()];
            a.amount = "4".into();
            a.preview_changes(None);
        }
        19 => a.exchange.mode = 1,
        20 => {
            a.filename = format!(
                "{}/../../tests/fixtures/ezdxf-r2010-plate.dxf",
                env!("CARGO_MANIFEST_DIR")
            )
        }
        21 => {
            a.xy = vec![[1., 5.], [12., 8.]];
            e.recovery.prompt = true;
        }
        _ => {}
    }
    d.fit();
    e.draft = Some(d);
    e
}
