//! Optional evidence collected only by a test binary. Never run the entire
//! command registry blindly: it also contains disk and application operations.
use super::*;
mod cases;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

fn directory() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        std::env::var_os("SOLIDARCAD_AUDIT_DIR").map(|v| {
            let path = PathBuf::from(v);
            std::fs::create_dir_all(&path).unwrap();
            path
        })
    })
    .as_ref()
}
fn note(category: &str, name: &str) {
    static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let Some(dir) = directory() else { return };
    let mut recorded = SEEN.lock().unwrap();
    let line = format!("{category}\t{name}");
    if recorded.insert(line.clone()) {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("observed.tsv"))
            .unwrap();
        writeln!(f, "{line}").unwrap();
    }
}
pub(super) fn executed(id: &str) {
    note("engine", id);
}
/// Optional source documents and arguments for comparison with SolidCraft CLI. Never
/// serialize a post-command solution into a starting document.
pub(super) fn example(a: &Studio2, b: &Book, ops: &[Op], after: &Session) {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    let Some(dir) = PATH.get_or_init(|| std::env::var_os("SOLIDARCAD_CASE_DIR").map(PathBuf::from))
    else {
        return;
    };
    if b.ops.len() > 25 || ops.len() != 1 || !allowed(&ops[0].0) {
        return;
    }
    let types = |s: &Session| {
        let state = s.model.state();
        let ss = state.sketch(s.active_sketch.unwrap()).unwrap();
        let sk = &ss.sketch;
        let mut out = BTreeSet::new();
        for c in &sk.constraints {
            out.insert(format!("2/{}", json!(c.kind)["type"].as_str().unwrap()));
        }
        for c in &sk.wire_constraints {
            out.insert(format!("3/{}", json!(c.kind)["type"].as_str().unwrap()));
        }
        out
    };
    let before = types(a.session.as_deref().unwrap());
    let added = types(after)
        .difference(&before)
        .cloned()
        .collect::<Vec<_>>();
    let (key, args) = &ops[0];
    let mut keys = vec![format!("cmd/{key}")];
    keys.extend(added);
    static BEST: Mutex<std::collections::BTreeMap<String, usize>> =
        Mutex::new(std::collections::BTreeMap::new());
    let mut best = BEST.lock().unwrap();
    for k in keys {
        let score = b.ops.len() * 10
            + usize::from(key.starts_with("insert_") || b.reference.is_some()) * 20;
        if best.get(&k).is_some_and(|s| *s <= score) {
            continue;
        }
        let data = json!({"book":b,"variables":b.variables, "key":key, "args":args,
            "clipboard":if key=="paste" {a.pending_copy.as_ref()} else {None}});
        let path = dir.join(format!("{k}.json"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, serde_json::to_vec(&data).unwrap()).unwrap();
        best.insert(k, score);
    }
}
pub(super) fn committed(ops: &[Op], s: &Session) {
    if directory().is_none() {
        return;
    }
    for (key, value) in ops {
        let id = if key.starts_with("parameters.") {
            key.clone()
        } else {
            format!("sketch.{key}")
        };
        note("commit", &id);
        if key == "draw.dimensioned"
            && let Some(base) = value["command"].as_str()
        {
            note("typed", base);
        }
    }
    if let Some(id) = s.active_sketch
        && let Some(ss) = s.model.state().sketch(id)
    {
        for c in &ss.sketch.constraints {
            note("constraint", json!(c.kind)["type"].as_str().unwrap());
        }
        for c in &ss.sketch.wire_constraints {
            note("wire", json!(c.kind)["type"].as_str().unwrap());
        }
    }
}

#[test]
fn registry_and_dimension_contracts() {
    solidcraft_engine::cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
    let mut ids = BTreeSet::new();
    let mut catalog = vec![];
    for s in solidcraft_engine::cmd::command_specs() {
        assert!(ids.insert(s.id), "duplicate {}", s.id);
        let mut route = String::new();
        if let Some(k) = s.id.strip_prefix("sketch.") {
            if let Some(roles) = solidcraft_engine::dimension_roles(s.id) {
                assert_eq!(roles, super::roles(k), "{k}");
            }
            if let Some((g, _)) = GROUPS
                .iter()
                .find(|(_, items)| items.iter().any(|(key, _)| *key == k))
            {
                route = format!("{g} / {}", label(k));
            } else if matches!(
                k,
                "insert_svg" | "insert_dxf" | "insert_airfoil" | "export_svg" | "export_dxf"
            ) {
                route = "Обмен".into();
            } else if matches!(k, "drag" | "drag_end") {
                route = "Перетаскивание".into();
            } else if k == "draw.dimensioned" {
                route = "Ввод при построении".into();
            } else if legacy_modify(k) {
                route = "Только воспроизведение истории".into();
            } else if allowed(k) {
                route = "Расширенная команда".into();
            } else {
                route = "Управление сеансом".into();
            }
        }
        catalog.push(json!({"id":s.id,"label":s.label,"tab":s.tab,"panel":s.panel,"params":s.params,"route":route,"undo":s.undoable,"planned":s.planned}));
    }
    if let Some(dir) = directory() {
        std::fs::write(
            dir.join("commands.json"),
            serde_json::to_vec_pretty(&catalog).unwrap(),
        )
        .unwrap();
    }
}
