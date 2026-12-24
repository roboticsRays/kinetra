//! Crash recovery for a folder project. Publishing the journal is the write-ahead
//! barrier. A target's digest tells which phase of its atomic rename survived.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const JOURNAL: &str = ".kinetra-save.json";
const LOCK: &str = ".kinetra-save.lock";
const LIMIT: u64 = 2_000_000;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    old: Option<Hash>,
    new: Hash,
    previous: Option<String>,
    staged: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Journal {
    version: u8,
    entries: Vec<Entry>,
}

fn leaf(p: &Path) -> Result<String> {
    Ok(p.file_name()
        .and_then(|s| s.to_str())
        .ok_or("Недопустимый путь записи")?
        .to_owned())
}

// A project is portable and can have come from outside. Never interpret a
// journal string as an absolute path, an arbitrary directory or a link.
fn target(root: &Path, name: &str) -> Result<PathBuf> {
    let (parent, base, allowed) = if let Some(base) = name.strip_prefix("Arduino/") {
        let dir = root.join("Arduino");
        if dir.is_symlink() || !dir.is_dir() {
            return Err("Проверьте папку Arduino".into());
        }
        let ext = Path::new(base).extension().and_then(|s| s.to_str());
        (
            dir,
            base,
            matches!(ext, Some("ino" | "cpp" | "h" | "hpp" | "c" | "sldrcircuit")),
        )
    } else {
        (
            root.to_owned(),
            name,
            name.to_lowercase().ends_with(".sldrcad") || name.ends_with(".parameters.xlsx")
                || name == "project.sldrproj" || name == super::super::folder::shared::BOOK,
        )
    };
    if !allowed
        || !super::super::folder::valid_name(base)
        || Path::new(base)
            .file_stem()
            .is_some_and(|s| s.to_string_lossy().to_lowercase().ends_with(".bak"))
    {
        return Err("Недопустимое имя файла в журнале сохранения".into());
    }
    Ok(parent.join(base))
}

pub(in crate::editor) fn pending(root: &Path) -> bool {
    let p = root.join(JOURNAL);
    p.is_symlink() || p.try_exists().unwrap_or(true)
}
pub(in crate::editor) fn ensure_clean(root: &Path) -> Result<()> {
    if pending(root) {
        return Err(format!(
            "Сохранение не завершено. Откройте проект заново для восстановления · {}",
            root.display()
        )
        .into());
    }
    Ok(())
}

// A snapshot can outlive a whole save. Merely checking for the journal
// at both ends can miss a writer that started and finished in between.
// Never create a lock in a read-only project or an immutable checkpoint.
pub(in crate::editor) fn snapshot(root: &Path, read: impl FnOnce() -> Result<()>) -> Result<()> {
    let path = root.join(LOCK);
    let busy = "Проект сохраняется в другом окне. Повторите создание копии.";
    let guard = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
        Ok(meta) if !meta.is_file() => return Err("Проверьте файл блокировки проекта".into()),
        Ok(_) => {
            let file = fs::File::open(&path)?;
            match file.try_lock_shared() {
                Ok(()) => Some(file),
                Err(std::fs::TryLockError::WouldBlock) => return Err(busy.into()),
                Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
            }
        }
    };
    ensure_clean(root)?;
    read()?;
    // The first writer creates this persistent file before changing any targets.
    if guard.is_none() && path.try_exists()? {
        return Err(busy.into());
    }
    ensure_clean(root)
}

pub(super) fn acquire(root: &Path) -> Result<fs::File> {
    let p = root.join(LOCK);
    if p.is_symlink() || !root.join("project.sldrproj").is_file() {
        return Err("Проверьте папку проекта и файл блокировки".into());
    }
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(p)?;
    // Writers of independent parts may reach the short publish phase
    // together. Recheck all versions under the lock after a bounded wait.
    for attempt in 0..=24 {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) if attempt < 24 =>
                std::thread::sleep(std::time::Duration::from_millis(25)),
            Err(std::fs::TryLockError::WouldBlock) => break,
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
    Err("В другом окне уже идёт сохранение проекта".into())
}

#[cfg(unix)]
fn sync_dir(dir: &Path) -> Result<()> {
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}
#[cfg(not(unix))]
fn sync_dir(_: &Path) -> Result<()> {
    Ok(())
}

fn sync_project(root: &Path) -> Result<()> {
    let code = root.join("Arduino");
    if code.is_dir() && !code.is_symlink() {
        sync_dir(&code)?;
    }
    sync_dir(root)
}

impl Journal {
    pub(super) fn publish(root: &Path, batch: &[Pending]) -> Result<()> {
        let mut entries = Vec::new();
        for item in batch {
            let name = item
                .path
                .strip_prefix(root)?
                .to_str()
                .ok_or("Проверьте путь проекта")?
                .replace('\\', "/");
            if target(root, &name)? != item.path {
                return Err("Путь вне проекта".into());
            }
            entries.push(Entry {
                name,
                old: item.expected,
                new: item.new_hash,
                previous: item.backup.as_deref().map(leaf).transpose()?,
                staged: leaf(item.temp.path())?,
            });
        }
        let data = serde_json::to_vec(&Self {
            version: 1,
            entries,
        })?;
        if data.len() as u64 > LIMIT {
            return Err("Слишком большой журнал сохранения".into());
        }
        sync_project(root)?;
        create(&root.join(JOURNAL), &data)?;
        sync_dir(root)
    }
}

pub(super) fn finish(root: &Path) -> Result<()> {
    sync_project(root)?;
    fs::remove_file(root.join(JOURNAL))?;
    sync_dir(root)
}

struct Paths {
    file: PathBuf,
    backup: Option<PathBuf>,
    staged: PathBuf,
}
impl Entry {
    fn paths(&self, root: &Path) -> Result<Paths> {
        let file = target(root, &self.name)?;
        let backup = match (&self.previous, self.old) {
            (Some(name), Some(_)) => {
                let stem = file.file_stem().unwrap().to_string_lossy();
                let ext = file.extension().unwrap().to_string_lossy();
                let valid = name
                    .strip_prefix(&format!("{stem}."))
                    .and_then(|s| s.strip_suffix(&format!(".bak.{ext}")))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()));
                if !valid {
                    return Err("Неверное имя резервной копии".into());
                }
                Some(file.with_file_name(name))
            }
            (None, None) => None,
            _ => return Err("Повреждён журнал резервных копий".into()),
        };
        if !self
            .staged
            .strip_prefix(".kinetra-next-")
            .is_some_and(|s| s.len() >= 6 && s.bytes().all(|c| c.is_ascii_alphanumeric()))
        {
            return Err("Неверное имя подготовленного файла".into());
        }
        let staged = file.with_file_name(&self.staged);
        Ok(Paths {
            file,
            backup,
            staged,
        })
    }
}

pub(in crate::editor) fn restore(root: &Path, complete: bool) -> Result<usize> {
    let _guard = acquire(root)?;
    let path = root.join(JOURNAL);
    let meta = fs::symlink_metadata(&path)?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err("Проверьте журнал сохранения".into());
    }
    let data = fs::read(&path)?;
    let journal: Journal = serde_json::from_slice(&data)?;
    if journal.version != 1 || journal.entries.is_empty() {
        return Err("Неизвестный формат журнала".into());
    }
    let mut names = BTreeSet::new();
    let mut plan = Vec::new();
    // Check ALL old/new identities and all required inputs before touching a
    // target. Re-running after another interruption is intentionally idempotent.
    for entry in &journal.entries {
        if !names.insert(entry.name.to_lowercase()) {
            return Err("Повторный файл в журнале".into());
        }
        let paths = entry.paths(root)?;
        let found = current(&paths.file)?;
        if found != entry.old && found != Some(entry.new) {
            return Err(format!("После сбоя файл изменился · {}. Сохраните внешнюю правку отдельно и проверьте версии.",entry.name).into());
        }
        let desired = if complete { Some(entry.new) } else { entry.old };
        if found != desired {
            let src = if complete {
                Some(&paths.staged)
            } else {
                paths.backup.as_ref()
            };
            if let Some(src) = src {
                check(src, desired)?;
            }
        }
        plan.push((paths, found, desired));
    }
    for (paths, found, desired) in &plan {
        if found == desired {
            continue;
        }
        check(&path, Some(digest(&data)))?;
        let source = if complete {
            Some(&paths.staged)
        } else {
            paths.backup.as_ref()
        };
        if let Some(src) = source {
            check(src, *desired)?;
            let bytes = fs::read(src)?;
            if Some(digest(&bytes)) != *desired {
                return Err("Копия изменилась во время восстановления".into());
            }
            check(&paths.file, *found)?;
            if found.is_some() {
                checkpoint(&paths.file, &bytes)?;
            } else {
                create(&paths.file, &bytes)?;
            }
        } else {
            // New file absent in the original set. Retain a rescue copy even
            // when reverting a journal supplied with an unfamiliar project.
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos();
            let ext = paths.file.extension().unwrap().to_string_lossy();
            let backup = paths.file.with_extension(format!("{stamp}.bak.{ext}"));
            check(&paths.file, *found)?;
            create(&backup, &fs::read(&paths.file)?)?;
            check(&backup, *found)?;
            check(&paths.file, *found)?;
            fs::remove_file(&paths.file)?;
        }
    }
    for (paths, _, desired) in &plan {
        check(&paths.file, *desired)?;
    }
    check(&path, Some(digest(&data)))?;
    finish(root)?;
    for ((paths, _, _), entry) in plan.iter().zip(&journal.entries) {
        if check(&paths.staged, Some(entry.new)).is_ok() {
            let _ = fs::remove_file(&paths.staged);
        }
    }
    Ok(plan.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    const FILES: [&str; 3] = [
        "Сборка.sldrcad",
        "Arduino/Arduino.ino",
        "Arduino/Arduino.sldrcircuit",
    ];

    fn sample() -> Result<tempfile::TempDir> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("Arduino"))?;
        fs::write(root.join("project.sldrproj"), b"project")?;
        for path in &FILES[..2] {
            fs::write(root.join(path), b"original")?;
        }
        Ok(dir)
    }

    #[test]
    fn snapshot_detects_first_writer_and_blocks_subsequent_writers() -> Result<()> {
        let project = sample()?;
        let root = project.path();
        assert!(snapshot(root, || {
            drop(acquire(root)?);
            Ok(())
        }).is_err());
        let writer = acquire(root)?;
        assert!(snapshot(root, || panic!("read while saving")).is_err());
        drop(writer);
        snapshot(root, || {
            let other = fs::OpenOptions::new().read(true).write(true).open(root.join(LOCK))?;
            assert!(matches!(other.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
            snapshot(root, || Ok(()))
        })?;
        drop(acquire(root)?);
        Ok(())
    }

    fn interrupt(root: &Path, after: usize) -> Result<()> {
        let mut batch = Batch::default();
        for path in FILES {
            let file = root.join(path);
            batch.add(&file, b"new", current(&file)?)?;
        }
        // The child exits without running destructors, including TempFile's.
        batch.commit_with(Some(root), |i| {
            if i == after {
                std::process::exit(79);
            }
            Ok(())
        })
    }

    fn crash(root: &Path, after: usize) -> Result<()> {
        let child = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "editor::storage::journal::tests::interrupted_at_each_file_boundary",
            ])
            .env("KINETRA_TEST_SAVE_ROOT", root)
            .env("KINETRA_TEST_SAVE_INDEX", after.to_string())
            .output()?;
        assert_eq!(
            child.status.code(),
            Some(79),
            "{} {}",
            String::from_utf8_lossy(&child.stdout),
            String::from_utf8_lossy(&child.stderr)
        );
        assert!(pending(root));
        Ok(())
    }

    #[test]
    fn interrupted_at_each_file_boundary() -> Result<()> {
        if let Some(root) = std::env::var_os("KINETRA_TEST_SAVE_ROOT") {
            return interrupt(
                Path::new(&root),
                std::env::var("KINETRA_TEST_SAVE_INDEX")?.parse()?,
            );
        }
        for complete in [true, false] {
            for index in 0..=3 {
                let dir = sample()?;
                let root = dir.path();
                crash(root, index)?;
                assert_eq!(restore(root, complete)?, 3);
                assert!(!pending(root));
                for (i, p) in FILES.iter().enumerate() {
                    if !complete && i == 2 {
                        assert!(!root.join(p).exists());
                    } else {
                        assert_eq!(
                            fs::read_to_string(root.join(p))?,
                            if complete { "new" } else { "original" }
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn storage_full_during_publish_rolls_back_the_whole_project() -> Result<()> {
        for index in 0..FILES.len() {
            let dir = sample()?;
            let root = dir.path();
            let mut batch = Batch::default();
            for name in FILES {
                let path = root.join(name);
                batch.add(&path, b"new", current(&path)?)?;
            }
            let result = batch.commit_with(Some(root), |i| {
                if i == index {
                    return Err(std::io::Error::from(std::io::ErrorKind::StorageFull).into());
                }
                Ok(())
            });
            let error = result.unwrap_err();
            assert_eq!(error.downcast_ref::<std::io::Error>().unwrap().kind(),
                       std::io::ErrorKind::StorageFull);
            assert!(!pending(root));
            assert_eq!(fs::read(root.join(FILES[0]))?, b"original");
            assert_eq!(fs::read(root.join(FILES[1]))?, b"original");
            assert!(!root.join(FILES[2]).exists());
        }
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn locked_second_file_restores_the_first_on_windows() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = sample()?;
        let root = dir.path();
        let mut batch = Batch::default();
        for name in FILES {
            let path = root.join(name);
            batch.add(&path, b"new", current(&path)?)?;
        }
        // Allow reads for hashing and backups but deny rename/delete.
        let guard = fs::OpenOptions::new().read(true).share_mode(1).open(root.join(FILES[1]))?;
        let mut reached = Vec::new();
        assert!(batch.commit_with(Some(root), |i| {
            reached.push(i);
            Ok(())
        }).is_err());
        drop(guard);
        assert_eq!(reached, [0, 1]);
        assert!(!pending(root));
        assert_eq!(fs::read(root.join(FILES[0]))?, b"original");
        assert_eq!(fs::read(root.join(FILES[1]))?, b"original");
        assert!(!root.join(FILES[2]).exists());
        Ok(())
    }

    #[test]
    fn refuses_changed_file_without_overwriting_other_files() -> Result<()> {
        let dir = sample()?;
        let root = dir.path();
        crash(root, 1)?;
        fs::write(root.join(FILES[2]), b"external")?;
        for action in [false, true] {
            assert!(restore(root, action).is_err());
            assert_eq!(fs::read(root.join(FILES[0]))?, b"new");
            assert_eq!(fs::read(root.join(FILES[1]))?, b"original");
            assert_eq!(fs::read(root.join(FILES[2]))?, b"external");
            assert!(pending(root));
        }
        Ok(())
    }
    #[test]
    fn rejects_escape_corrupt_backup_and_parallel_writer() -> Result<()> {
        let dir = sample()?;
        let root = dir.path();
        for file in [
            "../other.sldrcad",
            "Arduino/../a.ino",
            "Arduino/other/a.ino",
            "a.bak.sldrcad",
            "startup.exe",
        ] {
            assert!(target(root, file).is_err());
        }
        let guard = acquire(root)?;
        assert!(acquire(root).is_err());
        drop(guard);
        crash(root, 1)?;
        let journal: Journal = serde_json::from_slice(&fs::read(root.join(JOURNAL))?)?;
        let backup = journal.entries[0].paths(root)?.backup.unwrap();
        fs::write(backup, b"corrupt")?;
        assert!(restore(root, false).is_err());
        assert_eq!(fs::read(root.join(FILES[0]))?, b"new");
        restore(root, true)?;
        Ok(())
    }
}
