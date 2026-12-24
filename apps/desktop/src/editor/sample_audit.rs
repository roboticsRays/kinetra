//! Exercise the shipped CAD corpus. Rebuild through the public file path,
//! write only into a private directory, and compare the kernel results.
use super::*;
use std::path::{Path, PathBuf};

fn inputs(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            inputs(&path, out)?;
        } else if entry.file_type()?.is_file()
            && path.extension().is_some_and(|s| s == "sldrcad")
            && path.file_name().unwrap() != "plate-80.sldrcad"
        {
            out.push(path);
        }
    }
    Ok(())
}

fn cycle(path: &Path, dir: &Path) -> Result<(usize, usize)> {
    let source = File::load(path.to_str().ok_or("Недопустимый путь")?)?;
    let target = dir.join("copy.sldrcad");
    std::fs::write(&target, source.bytes()?)?;
    let output = File::load(target.to_str().unwrap())?;
    let shape = |d: &Document| {
        (
            d.parts.len(),
            d.deferred.len(),
            d.sketches.len(),
            d.deferred_sketches.len(),
            d.versions.len(),
            d.variables.len(),
            d.finished_parts().count(),
            d.views.empty_patterns.len(),
        )
    };
    if shape(&source) != shape(&output) || source.stored_hidden() != output.stored_hidden() {
        return Err("Изменился состав или видимость".into());
    }
    for (a, b) in source.parts.iter().zip(&output.parts) {
        let near = |x: f64, y: f64| (x - y).abs() <= 1e-7 * x.abs().max(1.);
        let eq = |x: [f64; 3], y: [f64; 3]| x.into_iter().zip(y).all(|(a, b)| near(a, b));
        let p = a.spec.component.pose;
        let q = b.spec.component.pose;
        if a.spec.model_id != b.spec.model_id
            || !near(a.volume, b.volume)
            || !eq(p.t, q.t)
            || ![[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]
                .into_iter()
                .all(|v| eq(p.dir(v), q.dir(v)))
            || a.spec.component.mates.len() != b.spec.component.mates.len()
        {
            return Err(format!("Тело {} изменилось при чтении", a.spec.model_id).into());
        }
        let (lo, hi) = a.body()?.bounds()?;
        let (u, v) = b.body()?.bounds()?;
        if !eq(lo, u) || !eq(hi, v) {
            return Err("Изменились габариты".into());
        }
    }
    for (_, part) in output.finished_parts() {
        if !part.step()?.contains("END-ISO-10303-21") {
            return Err("Незавершённый STEP".into());
        }
    }
    Ok((output.parts.len(), output.finished_parts().count()))
}

#[test]
fn shipped_model_roundtrips_and_step_export() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let temp = tempfile::tempdir()?;
    let mut paths = Vec::new();
    inputs(&root, &mut paths)?;
    paths.sort();
    assert!(!paths.is_empty());
    let mut failures = Vec::new();
    let (mut bodies, mut steps) = (0, 0);
    for path in &paths {
        match cycle(path, temp.path()) {
            Ok((n, m)) => {
                bodies += n;
                steps += m;
            }
            Err(e) => failures.push(format!("{} · {e}", path.display())),
        }
    }
    println!(
        "CAD examples {} · bodies {bodies} · STEP {steps}",
        paths.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}
