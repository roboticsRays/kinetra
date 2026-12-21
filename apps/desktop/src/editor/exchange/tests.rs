use super::*;

fn editor() -> Result<Editor> {
    Ok(Editor::new(Studio::new(build(Plate::SAMPLE)?)))
}
fn tetra(ascii: bool, n: usize) -> Vec<u8> {
    let p = [[0f32, 0., 0.], [8., 0., 0.], [0., 8., 0.], [0., 0., 8.]];
    let mut bytes = if ascii {
        b"solid sample\n".to_vec()
    } else {
        let mut b = vec![0; 80];
        b[..5].copy_from_slice(b"solid");
        b.extend_from_slice(&(n as u32).to_le_bytes());
        b
    };
    for face in [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]].iter().take(n) {
        if ascii {
            writeln!(bytes, "facet normal 0 0 0\nouter loop").unwrap();
            for &i in face {
                let [x, y, z] = p[i];
                writeln!(bytes, "vertex {x} {y} {z}").unwrap();
            }
            writeln!(bytes, "endloop\nendfacet").unwrap();
        } else {
            bytes.extend_from_slice(&[0; 12]);
            for &i in face {
                for v in p[i] {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
            bytes.extend_from_slice(&[0; 2]);
        }
    }
    if ascii {
        bytes.extend_from_slice(b"endsolid sample\n");
    }
    bytes
}
fn job(path: PathBuf, unit: f64, convert: bool) -> Job {
    Job::File {
        path,
        unit,
        convert,
        repair: false,
    }
}
fn round_trip(doc: &Document) -> Result<Document> {
    File::restore(serde_json::from_slice(&doc.bytes()?)?)
}

#[test]
fn stl_is_embedded_and_conversion_is_undoable() -> Result<()> {
    let mut e = editor()?;
    {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Деталь.STL");
        std::fs::write(&path, tetra(true, 4))?;
        e.accept_exchange(job(path, 1., false).prepare()?)?;
    }
    assert!(e.doc.parts.is_empty());
    assert_eq!(e.doc.file_format(), "solidarcad.sketch/46");
    let saved = round_trip(&e.doc)?;
    let mesh = saved.visible_stls().next().unwrap().clone();
    assert_eq!(mesh.display().next().unwrap().triangles.len(), 4);
    assert_eq!(mesh.name, "Деталь");
    e.accept_exchange(
        Job::Convert {
            mesh,
            repair: false,
            keep: false,
        }
        .prepare()?,
    )?;
    assert_eq!(e.doc.parts.len(), 1);
    assert!(e.doc.views.meshes.is_empty());
    assert!((round_trip(&e.doc)?.parts[0].volume - 512. / 6.).abs() < 1e-5);
    e.travel(false);
    assert_eq!(e.doc.visible_stls().count(), 1);
    assert!(e.doc.parts.is_empty());
    e.travel(true);
    assert_eq!(e.doc.parts.len(), 1);
    assert!(e.doc.views.meshes.is_empty());
    Ok(())
}

#[test]
fn binary_stl_scale_keep_and_direct_conversion() -> Result<()> {
    let mut e = editor()?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("tetra.stl");
    std::fs::write(&path, tetra(false, 4))?;
    e.accept_exchange(job(path.clone(), 10., false).prepare()?)?;
    let mesh = e.doc.views.meshes[0].clone();
    assert_eq!(mesh.source.render.get().unwrap().bounds.1, [80.; 3]);
    e.accept_exchange(
        Job::Convert {
            mesh,
            repair: false,
            keep: true,
        }
        .prepare()?,
    )?;
    assert_eq!(e.doc.views.meshes.len(), 1);
    assert_eq!(round_trip(&e.doc)?.visible_stls().count(), 0);
    assert!((e.doc.parts[0].volume - 512000. / 6.).abs() < 1e-4);
    e.accept_exchange(job(path, 1., true).prepare()?)?;
    assert_eq!(e.doc.parts.len(), 2);
    assert!((e.doc.parts[1].volume - 512. / 6.).abs() < 1e-5);
    Ok(())
}

#[test]
fn open_stl_stays_visible_and_does_not_create_a_body() -> Result<()> {
    let mut e = editor()?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("surface.stl");
    std::fs::write(&path, tetra(true, 1))?;
    e.accept_exchange(job(path.clone(), 1., false).prepare()?)?;
    let mesh = e.doc.views.meshes[0].clone();
    assert!(
        Job::Convert {
            mesh,
            repair: false,
            keep: false
        }
        .prepare()
        .is_err()
    );
    assert_eq!(round_trip(&e.doc)?.visible_stls().count(), 1);
    assert!(e.doc.parts.is_empty());
    std::fs::write(&path, b"broken")?;
    assert!(job(path, 1., false).prepare().is_err());
    Ok(())
}

#[test]
fn step_and_stp_append_real_bodies() -> Result<()> {
    let mut e = editor()?;
    let sample = build(Plate::SAMPLE)?;
    let dir = tempfile::tempdir()?;
    for ext in ["step", "STP"] {
        let path = dir.path().join(format!("Плита.{ext}"));
        std::fs::write(&path, &sample.step)?;
        e.accept_exchange(job(path, 1., false).prepare()?)?;
    }
    let d = round_trip(&e.doc)?;
    assert_eq!(d.parts.len(), 2);
    assert_ne!(d.parts[0].spec.model_id, d.parts[1].spec.model_id);
    for p in &d.parts {
        assert!((p.volume - sample.volume).abs() < sample.volume * 1e-5);
    }
    Ok(())
}

#[test]
#[ignore = "Specify local STEP and STL samples with KINETRA_EXCHANGE_SAMPLES"]
fn exchange_local_models() {
    let Some(files) = std::env::var_os("KINETRA_EXCHANGE_SAMPLES") else {
        return;
    };
    for path in std::env::split_paths(&files) {
        let start = std::time::Instant::now();
        println!("Reading {}", path.display());
        let result = job(path, 1., false).prepare().and_then(|prepared| {
            if let Prepared::Bodies(ref items, _) = prepared {
                println!(
                    "{} bodies, {} bytes, max {}",
                    items.len(),
                    items.iter().map(|s| s.record.len()).sum::<usize>(),
                    items
                        .iter()
                        .map(|s| s.record.len())
                        .max()
                        .unwrap_or_default()
                );
            }
            let mut e = editor()?;
            e.accept_exchange(prepared)?;
            println!("File size {} bytes", e.doc.bytes()?.len());
            round_trip(&e.doc)?;
            Ok(())
        });
        println!("Result {result:?} in {:?}", start.elapsed());
        assert!(result.is_ok());
    }
}

#[test]
fn bracket_becomes_editable_and_exports_to_step() -> Result<()> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/step-stl-block.stl");
    let mut e = editor()?;
    e.accept_exchange(job(path, 1., true).prepare()?)?;
    let doc = round_trip(&e.doc)?;
    let part = &doc.parts[0];
    assert!((part.volume - 8064.).abs() < 1e-4);
    let step = solidarcad_step::step(part.body()?)?;
    assert!(step.contains("MANIFOLD_SOLID_BREP"));
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("export.step");
    std::fs::write(&path, step)?;
    e.accept_exchange(job(path, 1., false).prepare()?)?;
    assert!((e.doc.parts[1].volume - part.volume).abs() < 1e-4);
    Ok(())
}

#[test]
fn optional_repair_fills_missing_cap() -> Result<()> {
    let sample = include_str!("../../../../../examples/step-stl-block.stl");
    let mut facets = sample
        .split("  facet normal ")
        .skip(1)
        .take(20)
        .collect::<Vec<_>>();
    facets.drain(4..8);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("no-cap.stl");
    std::fs::write(
        &path,
        format!(
            "solid bracket\n  facet normal {}",
            facets.join("  facet normal ")
        ),
    )?;
    assert!(job(path.clone(), 1., true).prepare().is_err());
    let mut e = editor()?;
    e.accept_exchange(
        Job::File {
            path,
            unit: 1.,
            convert: true,
            repair: true,
        }
        .prepare()?,
    )?;
    assert!((e.doc.parts[0].volume - 8064.).abs() < 1e-4);
    Ok(())
}
