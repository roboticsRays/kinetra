//! The OS lock is authoritative. The JSON file is only the owner's label:
//! it may outlive a crashed process, and must never prevent a new checkout.
use super::*;
use std::io::{ErrorKind, Read};

const DIR: &str = ".kinetra-locks";
#[derive(Serialize, Deserialize)]
struct Label {
    part: String,
    name: String,
    token: String,
}

fn key(part: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(part.to_lowercase().as_bytes()))
}

fn label(path: &Path) -> Option<Label> {
    if !regular(path) {
        return None;
    }
    let f = fs::File::open(path).ok()?;
    if f.metadata().ok()?.len() > 4096 {
        return None;
    }
    let owner: Label = serde_json::from_reader(f.take(4097)).ok()?;
    (cad_name(&owner.part)
        && !owner.name.trim().is_empty()
        && owner.name.chars().count() <= 40
        && !owner.name.chars().any(char::is_control)
        && path.file_stem()?.to_str()? == key(&owner.part))
    .then_some(owner)
}

fn directory(root: &Path, create: bool) -> Result<Option<PathBuf>> {
    let dir = root.join(DIR);
    if create
        && let Err(e) = fs::create_dir(&dir)
        && e.kind() != ErrorKind::AlreadyExists
    {
        return Err(e.into());
    }
    match fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() && !m.is_symlink() => Ok(Some(dir)),
        Err(e) if !create && e.kind() == ErrorKind::NotFound => Ok(None),
        _ => Err("Недоступна папка блокировок проекта".into()),
    }
}

pub(super) fn owners(root: &Path) -> Result<BTreeMap<String, String>> {
    let mut owners = BTreeMap::new();
    let Some(dir) = directory(root, false)? else {
        return Ok(owners);
    };
    for item in fs::read_dir(dir)? {
        let path = item?.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Some(info) = label(&path) else {
            continue;
        };
        let guard = path.with_extension("lock");
        if !regular(&guard) {
            continue;
        }
        let file = fs::File::open(guard)?;
        match file.try_lock_shared() {
            Ok(()) => continue,
            Err(fs::TryLockError::WouldBlock) => {
                owners.insert(info.part, info.name);
            }
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
    Ok(owners)
}

pub(in crate::editor::folder) struct Guard {
    file: fs::File,
    path: PathBuf,
    info: Label,
    pub(super) pinned: bool,
}
impl Guard {
    pub(super) fn owner(&self) -> &str {
        &self.info.name
    }
    fn acquire(root: &Path, part: &str, name: String) -> Result<Option<Self>> {
        if !cad_name(part) {
            return Err("Проверьте имя детали".into());
        }
        let dir = directory(root, true)?.unwrap();
        let path = dir.join(key(part)).with_extension("lock");
        if path.is_symlink() || (path.try_exists()? && !regular(&path)) {
            return Err("Недопустимый файл блокировки".into());
        }
        // Never remove or replace this file. Two processes must always
        // contend for the same object, including during handover.
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)?;
        match file.try_lock() {
            Ok(()) => (),
            Err(fs::TryLockError::WouldBlock) => return Ok(None),
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
        let path = path.with_extension("json");
        if path.is_symlink() {
            return Err("Недопустимая ссылка в папке блокировок".into());
        }
        let mut pending = tempfile::Builder::new()
            .prefix("edit-")
            .rand_bytes(24)
            .tempfile_in(&dir)?;
        let token = pending
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let info = Label {
            part: part.into(),
            name,
            token,
        };
        serde_json::to_writer(&mut pending, &info)?;
        pending.persist(&path)?;
        Ok(Some(Self {
            file,
            path,
            info,
            pinned: false,
        }))
    }
    fn verify(&self) -> Result<()> {
        self.file.metadata()?;
        if !label(&self.path).is_some_and(|o| o.token == self.info.token) {
            return Err(format!(
                "Потеряна блокировка «{}». Сохраните копию проекта.",
                self.info.part
            )
            .into());
        }
        Ok(())
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        if self.verify().is_ok() {
            let _ = fs::remove_file(&self.path);
        }
        // Closing the handle releases the OS lock even on process exit.
    }
}

impl Team {
    pub(in crate::editor::folder) fn read_locks(&mut self, root: &Path) -> Result<()> {
        self.update_owners(owners(root)?);
        Ok(())
    }
    pub(super) fn identity(&self) -> String {
        let name = self.alias.trim();
        if !name.is_empty() && !name.chars().any(char::is_control) {
            return name.chars().take(40).collect();
        }
        std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .ok()
            .filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control))
            .map(|s| s.chars().take(40).collect())
            .unwrap_or_else(|| format!("Конструктор {}", std::process::id()))
    }
    pub(in crate::editor::folder) fn external(&self, part: &str) -> Option<&str> {
        if self.held.contains_key(part) {
            return None;
        }
        self.owners.get(part).map(String::as_str)
    }
    pub(in crate::editor::folder) fn owns(&self, part: &str) -> bool {
        self.held.contains_key(part)
    }
    pub(super) fn update_owners(&mut self, mut owners: BTreeMap<String, String>) {
        owners.retain(|part, _| !self.held.contains_key(part));
        self.owners = owners;
    }
    fn occupied(&mut self, root: &Path, part: &str) -> String {
        let path = root.join(DIR).join(key(part)).with_extension("json");
        let who = label(&path)
            .map(|o| o.name)
            .unwrap_or_else(|| "другой конструктор".into());
        self.owners.insert(part.into(), who.clone());
        self.next = None;
        format!("Только просмотр · {} редактирует {}", who, part)
    }
}

// Keep temporary guards alive through the journal commit. A parameter
// recalculation may span models checked out by other designers. Only defer
// a *pure* projection onto the saved model, never a user's geometry edits.
impl Editor {
    pub(in crate::editor::folder) fn save_locks(
        &mut self,
    ) -> Result<(Vec<Guard>, BTreeSet<String>)> {
        let p = self.folder.as_mut().ok_or("Нет проекта")?;
        let mut guards = vec![];
        let mut deferred = BTreeSet::new();
        let active = filename(&self.path);
        let edits = p
            .tabs
            .iter()
            .filter(|(_, t)| t.dirty)
            .map(|(n, t)| (n.as_str(), &t.doc, t.baseline.as_ref()))
            .chain(
                self.project
                    .dirty
                    .then_some((active, &self.doc, self.baseline.as_ref())),
            );
        for (name, doc, base) in edits {
            if let Some(lock) = p.team.held.get(name) {
                lock.verify()?;
            } else if let Some(guard) = Guard::acquire(&p.root, name, p.team.identity())? {
                guards.push(guard);
            } else if p.shared.contains(name)
                && let Some(before) = base.and_then(|b| b.base.as_deref())
                && sync::equivalent(doc, &p.shared.overlay(name, before)?)?
            {
                deferred.insert(name.to_owned());
            } else {
                return Err(p.team.occupied(&p.root, name).into());
            }
        }
        Ok((guards, deferred))
    }
    pub(in crate::editor) fn verify_edit(&self) -> Result<()> {
        if let Some(p) = &self.folder {
            p.team
                .held
                .get(filename(&self.path))
                .ok_or("Нет блокировки детали")?
                .verify()?;
        }
        Ok(())
    }
}

impl Editor {
    pub(in crate::editor) fn edit_owner(&self) -> Option<&str> {
        self.folder.as_ref()?.team.external(filename(&self.path))
    }
    pub(in crate::editor) fn take_edit(&mut self) -> Result<()> {
        let Some(p) = &mut self.folder else {
            return Ok(());
        };
        let part = filename(&self.path);
        if p.team.owns(part) {
            return Ok(());
        }
        let Some(guard) = Guard::acquire(&p.root, part, p.team.identity())? else {
            return Err(p.team.occupied(&p.root, part).into());
        };
        // Another editor may have saved and released just before this click.
        // Do not start a new draft using the previous version of the model.
        p.team.force = true;
        let path = p.root.join(part);
        let base = self.baseline.as_ref().ok_or("Сначала обновите деталь")?;
        storage::check(&path, base.expected(&path))?;
        if let Some((hash, _)) = &base.workbook {
            storage::check(&path.with_extension("parameters.xlsx"), Some(*hash))?;
        }
        p.team.owners.remove(part);
        p.team.held.insert(part.into(), guard);
        Ok(())
    }
    pub(in crate::editor) fn begin_edit(&mut self) -> bool {
        match self.take_edit() {
            Ok(()) => true,
            Err(e) => {
                self.message = e.to_string();
                false
            }
        }
    }
    pub(in crate::editor) fn release_idle_edits(&mut self) {
        if !self
            .folder
            .as_ref()
            .is_some_and(|p| !p.team.held.is_empty())
        {
            return;
        }
        let editing = self.team_busy() || self.project.dirty;
        let active = filename(&self.path);
        let p = self.folder.as_mut().unwrap();
        let before = p.team.held.len();
        p.team.held.retain(|name, lock| {
            lock.pinned
                || if name == active {
                    editing
                } else {
                    p.tabs.get(name).is_some_and(|t| t.dirty)
                }
        });
        if p.team.held.len() != before {
            p.team.next = None;
        }
    }
    pub(in crate::editor) fn pin_edit(&mut self) -> Result<()> {
        self.take_edit()?;
        let p = self.folder.as_mut().ok_or("Нет проекта")?;
        p.team.held.get_mut(filename(&self.path)).unwrap().pinned = true;
        Ok(())
    }
    pub(super) fn finish_edit(&mut self) -> Result<()> {
        if self.team_busy() || self.code.dirty() {
            return Err("Сначала завершите операцию".into());
        }
        if self.project.dirty {
            self.save_all()?;
        }
        if let Some(p) = &mut self.folder {
            p.team.held.remove(filename(&self.path));
        }
        Ok(())
    }
}
