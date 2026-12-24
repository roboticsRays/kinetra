//! Only paths, hashes and presence markers cross the worker boundary. CAD
//! documents and their native geometry stay on the editor thread.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, Write};
use std::time::SystemTime;

const PREFIX: &str = ".kinetra-team-";
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Peer {
    pub name: String,
    pub part: String,
    pub editing: bool,
}
pub(super) struct Presence {
    file: tempfile::NamedTempFile,
}
impl Presence {
    pub(super) fn join(root: &Path) -> Result<Self> {
        let file = tempfile::Builder::new()
            .prefix(PREFIX)
            .suffix(".json")
            .rand_bytes(18)
            .tempfile_in(root)?;
        Ok(Self { file })
    }
    pub(super) fn writer(&self, peer: Peer) -> Result<Heartbeat> {
        Ok(Heartbeat {
            file: self.file.as_file().try_clone()?,
            own: self.file.path().to_owned(),
            peer,
        })
    }
}
pub(super) struct Heartbeat {
    file: fs::File,
    own: PathBuf,
    peer: Peer,
}
impl Heartbeat {
    fn send(&mut self) -> Result<()> {
        self.file.rewind()?;
        let bytes = serde_json::to_vec(&self.peer)?;
        self.file.write_all(&bytes)?;
        self.file.set_len(bytes.len() as u64)?;
        self.file.flush()?;
        // A Windows share may defer the modification time until close.
        self.file.set_modified(SystemTime::now())?;
        Ok(())
    }
}
fn peer(path: &Path) -> Option<Peer> {
    let file = fs::File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if metadata.len() > 2048
        || SystemTime::now()
            .duration_since(metadata.modified().ok()?)
            .unwrap_or_default()
            > Duration::from_secs(20)
    {
        return None;
    }
    let p: Peer = serde_json::from_reader(file.take(2049)).ok()?;
    (p.name.chars().count() <= 40 && !p.name.chars().any(char::is_control) && cad_name(&p.part))
        .then_some(p)
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Stamp {
    pub hash: storage::Hash,
    modified: Option<SystemTime>,
    size: u64,
    created: Option<SystemTime>,
}
pub(super) type Files = BTreeMap<String, Stamp>;
pub(super) struct Scan {
    pub files: Files,
    pub peers: Vec<Peer>,
    pub owners: BTreeMap<String, String>,
}
pub(super) fn inspect(root: &Path, old: &Files, mut heartbeat: Option<Heartbeat>) -> Result<Scan> {
    if let Some(h) = &mut heartbeat {
        h.send()?;
    }
    storage::journal::ensure_clean(root)?;
    let mut files = Files::new();
    let mut peers = vec![];
    for entry in fs::read_dir(root)? {
        let item = entry?;
        let Ok(name) = item.file_name().into_string() else {
            continue;
        };
        if !item.file_type()?.is_file() {
            continue;
        }
        let path = item.path();
        if name.starts_with(PREFIX) && name.ends_with(".json") {
            if heartbeat.as_ref().is_none_or(|h| h.own != path)
                && let Some(p) = peer(&path)
            {
                peers.push(p);
            }
            continue;
        }
        let model = cad_name(&name);
        if !model && name != INDEX && name != shared::BOOK && !name.ends_with(".parameters.xlsx") {
            continue;
        }
        if name.starts_with("~$") {
            continue;
        }
        let meta = item.metadata()?;
        let limit = if model { 32_000_000 } else { 8_000_000 };
        if meta.len() > limit {
            return Err(format!("Слишком большой файл · {name}").into());
        }
        let mut stamp = Stamp {
            hash: [0; 32],
            size: meta.len(),
            modified: meta.modified().ok(),
            created: meta.created().ok(),
        };
        if let Some(last) = old.get(&name)
            && stamp.modified.is_some()
            && stamp.modified == last.modified
            && stamp.created == last.created
            && stamp.size == last.size
        {
            stamp.hash = last.hash;
        } else {
            let mut sha = Sha256::new();
            if std::io::copy(&mut fs::File::open(&path)?.take(limit + 1), &mut sha)? != stamp.size {
                return Err("Идёт запись файлов проекта".into());
            }
            stamp.hash = sha.finalize().into();
        }
        files.insert(name, stamp);
    }
    storage::journal::ensure_clean(root)?;
    if !files.contains_key(INDEX) {
        return Err("Папка проекта недоступна".into());
    }
    peers.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Scan {
        files,
        peers,
        owners: locks::owners(root)?,
    })
}
