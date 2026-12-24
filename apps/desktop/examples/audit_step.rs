//! Audit the STEP packages produced by a supplied Kinetra executable.
//! Output is CSV on stdout. Diagnostics go to stderr. --strict fails on warnings.
use solidcraft_engine::kernel;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn collect(dir: &Path, paths: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            collect(&path, paths)?;
        } else if kind.is_file() && path.extension().is_some_and(|x| x == "sldrcad") {
            paths.push(path);
        }
    }
    Ok(())
}

fn decimal(n: f64) -> String {
    n.to_string().replace('.', ",")
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\"").replace(['\r', '\n'], " "))
}

fn main() -> Result<()> {
    let exe = std::env::args_os()
        .nth(1)
        .ok_or("Supply the path to Kinetra")?;
    let strict = std::env::args_os().skip(2).any(|s| s == "--strict");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut paths = Vec::new();
    collect(&root, &mut paths)?;
    paths.sort();
    let mut projects = 0;
    let mut files = 0;
    let mut bodies = 0;
    let mut warnings = 0;
    let mut bad = 0;
    println!(
        "\u{feff}Проект;Файл STEP;Тел в STEP;Объём по CSV, мм³;Сумма объёмов STEP, мм³;Абс. разница, мм³;Сверка объёма;Предупреждения импорта"
    );
    for path in paths {
        let data: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
        if !data["profiles"].as_array().is_some_and(|a| !a.is_empty()) {
            continue;
        }
        let name = path
            .strip_prefix(&root)?
            .to_string_lossy()
            .replace('\\', "/");
        let work = tempfile::tempdir()?;
        let package = work.path().join("step");
        let out = Command::new(&exe)
            .arg("--export-components")
            .arg(&path)
            .arg(&package)
            .output()?;
        if !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr);
            // Its only body is after the rollback marker.
            if name == "view3d-datum-marker.sldrcad" && why.contains("Добавьте тело") {
                continue;
            }
            return Err(format!("{name}: {why}").into());
        }
        let table = fs::read_to_string(package.join("components.csv"))?;
        let mut count = 0;
        for row in table.lines().skip(1) {
            // The final two fields are unquoted. Earlier names may contain semicolons.
            let (left, file) = row.rsplit_once(';').ok_or("Missing STEP path")?;
            count += 1;
            if file != format!("part-{count:03}.step") {
                return Err(format!("{name}: unexpected file {file}").into());
            }
            let expected: f64 = left
                .rsplit_once(';')
                .ok_or("Missing volume")?
                .1
                .replace(',', ".")
                .parse()?;
            let text = fs::read_to_string(package.join(file))?;
            let imported = kernel::step_import(&text).map_err(|e| format!("{name}/{file}: {e}"))?;
            let mut sum = 0.;
            for item in &imported.bodies {
                sum += item
                    .body
                    .volume_at(1e-8)
                    .ok_or_else(|| format!("{name}/{file}: missing volume"))?
                    .abs();
            }
            let n = imported.bodies.len();
            bodies += n;
            files += 1;
            let warn = imported.warnings.join(" | ");
            if !warn.is_empty() {
                warnings += 1;
                eprintln!("{name}/{file}: {warn}");
            }
            let delta = (sum - expected).abs();
            let ok = n > 0
                && sum > 0.
                && sum.is_finite()
                && expected.is_finite()
                && delta <= 1e-4_f64.max(1e-6 * expected.abs().max(sum));
            bad += usize::from(!ok);
            println!(
                "{};{file};{n};{};{};{};{};{}",
                quote(&format!("examples/{name}")),
                decimal(expected),
                decimal(sum),
                decimal(delta),
                if ok { "OK" } else { "Проверить" },
                quote(&warn)
            );
        }
        if count == 0 {
            return Err(format!("{name}: empty package").into());
        }
        projects += 1;
    }
    eprintln!(
        "Projects {projects} | STEP {files} | solids {bodies} | mismatch {bad} | warnings {warnings}"
    );
    if files == 0 || bad > 0 || (strict && warnings > 0) {
        return Err("STEP audit failed".into());
    }
    Ok(())
}
