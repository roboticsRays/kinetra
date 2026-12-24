//! Stage beside the destination, validate the entire set, then publish.
//! Folder saves also take a process lock and journal the complete set.
pub(super) mod journal;
use super::Result;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub(super) type Hash = [u8; 32];
pub(super) fn digest(data: &[u8]) -> Hash {
    Sha256::digest(data).into()
}

#[derive(Clone)]
pub(super) struct Baseline {
    path: PathBuf,
    hash: Hash,
    // Keep disk state outside undoable document snapshots.
    pub(super) workbook: Option<(Hash, Vec<super::atelier::Variable>)>,
    // The last disk version, separate from local history. Used to distinguish
    // project-wide recalculation from a second edit to the same part.
    pub(super) base: Option<std::rc::Rc<super::Document>>,
}
impl Baseline {
    pub fn new(path: &Path, bytes: &[u8]) -> Self {
        Self { path: path.to_owned(), hash: digest(bytes), workbook: None, base: None }
    }
    pub fn expected(&self, path: &Path) -> Option<Hash> {
        (self.path == path).then_some(self.hash)
    }
}

pub(super) fn current(path: &Path) -> Result<Option<Hash>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(m) if !m.is_file() || m.permissions().readonly() => {
            return Err(format!(
                "Для записи нужен обычный доступный файл · {}",
                path.display()
            )
            .into());
        }
        _ => {}
    }
    let mut hash = Sha256::new();
    std::io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(Some(hash.finalize().into()))
}

pub(super) fn check(path: &Path, expected: Option<Hash>) -> Result<()> {
    if current(path)? != expected {
        return Err(format!(
            "Файл изменён вне проекта или удалён · {}. Сохраните свою версию под другим именем.",
            path.display()
        )
        .into());
    }
    Ok(())
}

fn stage(path: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::Builder::new()
        .prefix(".kinetra-next-")
        .rand_bytes(14)
        .tempfile_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    Ok(temp)
}

pub(super) fn create(path: &Path, bytes: &[u8]) -> Result<()> {
    stage(path, bytes)?.persist_noclobber(path)?;
    Ok(())
}

// The recovery directory is private to the editor. Its filenames are unique per session.
pub(super) fn checkpoint(path: &Path, bytes: &[u8]) -> Result<()> {
    stage(path, bytes)?.persist(path)?;
    Ok(())
}

struct Pending {
    path: PathBuf,
    expected: Option<Hash>,
    new_hash: Hash,
    temp: NamedTempFile,
    backup: Option<PathBuf>,
}
#[derive(Default)]
pub(super) struct Batch(Vec<Pending>, Vec<(PathBuf, Hash)>);
impl Batch {
    // Files read to calculate this batch, but not rewritten by it.
    pub fn depend_on(&mut self, path: PathBuf, expected: Hash) {
        self.1.push((path, expected));
    }
    pub fn add(&mut self, path: &Path, data: &[u8], expected: Option<Hash>) -> Result<()> {
        if self.0.iter().any(|entry| entry.path == path) {
            return Err(format!("Повторный путь в проекте · {}", path.display()).into());
        }
        check(path, expected)?;
        self.0.push(Pending {
            path: path.to_owned(),
            expected,
            new_hash: digest(data),
            temp: stage(path, data)?,
            backup: None,
        });
        Ok(())
    }

    pub fn commit(self) -> Result<()> {
        self.commit_with(None, |_| Ok(()))
    }

    pub fn commit_project(self, root: &Path) -> Result<()> {
        self.commit_with(Some(root), |_| Ok(()))
    }

    fn commit_with(
        mut self,
        root: Option<&Path>,
        mut before: impl FnMut(usize) -> Result<()>,
    ) -> Result<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        let _guard = root.map(journal::acquire).transpose()?;
        if let Some(root) = root {
            journal::ensure_clean(root)?;
        }
        for (path, hash) in &self.1 { check(path, Some(*hash))?; }
        // One rename has no intermediate mixed version.
        let root = root.filter(|_| self.0.len() > 1);
        // Backups are ready before the first destination changes.
        for item in &mut self.0 {
            check(&item.path, item.expected)?;
            if let Some(expected) = item.expected {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_nanos();
                let ext = item
                    .path
                    .extension()
                    .and_then(|v| v.to_str())
                    .unwrap_or("bak");
                let bak = item.path.with_extension(format!("{stamp}.bak.{ext}"));
                let mut data = Vec::new();
                fs::File::open(&item.path)?
                    .take(32_000_001)
                    .read_to_end(&mut data)?;
                if digest(&data) != expected {
                    return Err(
                        format!("Файл изменён при сохранении · {}", item.path.display()).into(),
                    );
                }
                create(&bak, &data)?;
                item.backup = Some(bak);
            }
        }
        if let Some(root) = root {
            journal::Journal::publish(root, &self.0)?;
        }
        let mut saved: Vec<(PathBuf, Hash, Option<PathBuf>)> = Vec::new();
        for (index, item) in self.0.into_iter().enumerate() {
            let publish = || -> Result<()> {
                before(index)?;
                if index == 0 { for (path, hash) in &self.1 { check(path, Some(*hash))?; } }
                check(&item.path, item.expected)?;
                if item.expected.is_some() {
                    item.temp.persist(&item.path)?;
                } else {
                    item.temp.persist_noclobber(&item.path)?;
                }
                Ok(())
            };
            if let Err(e) = publish() {
                let mut failed = Vec::new();
                for (p, hash, bak) in saved.into_iter().rev() {
                    if undo_write(&p, hash, bak).is_err() {
                        failed.push(p.display().to_string());
                    }
                }
                if !failed.is_empty() {
                    return Err(format!(
                        "{e}. Не удалось отменить запись · {}. Проверьте копии .bak",
                        failed.join(", ")
                    )
                    .into());
                }
                if let Some(root) = root {
                    journal::finish(root)?;
                }
                return Err(e);
            }
            saved.push((item.path, item.new_hash, item.backup));
        }
        #[cfg(test)]
        if root.is_some() {
            before(saved.len())?;
        }
        if let Some(root) = root {
            journal::finish(root)?;
        }
        Ok(())
    }
}

fn undo_write(path: &Path, hash: Hash, bak: Option<PathBuf>) -> Result<()> {
    // Don't roll back over someone else's edits.
    check(path, Some(hash))?;
    if let Some(old) = bak {
        checkpoint(path, &fs::read(old)?)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_batch_restores_prior_files_and_leaves_no_partial_new_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let a = dir.path().join("a.sldrcad");
        let b = dir.path().join("b.ino");
        let c = dir.path().join("b.sldrcircuit");
        create(&a, b"old")?;
        let mut txn = Batch::default();
        txn.add(&a, b"new", Some(digest(b"old")))?;
        txn.add(&b, b"new sketch", None)?;
        txn.add(&c, b"new scene", None)?;
        let result = txn.commit_with(None, |i| if i == 2 { Err("test".into()) } else { Ok(()) });
        assert!(result.is_err());
        assert_eq!(fs::read(&a)?, b"old");
        assert!(!b.exists() && !c.exists());
        Ok(())
    }
    #[test]
    fn batch_rechecks_late_changes_before_publish() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.sldrcad");
        create(&path, b"old")?;
        let mut txn = Batch::default();
        txn.add(&path, b"ours", Some(digest(b"old")))?;
        let r = txn.commit_with(None, |_| {
            fs::write(&path, b"theirs")?;
            Ok(())
        });
        assert!(r.is_err());
        assert_eq!(fs::read(&path)?, b"theirs");
        Ok(())
    }
}
