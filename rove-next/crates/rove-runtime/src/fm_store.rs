//! Trusted control-plane patch catalog. Single-writer, create-only publication.
use rove_audio::fm_instrument::{sysex, FmPatch, BANK_BYTES};
use rove_sdk::app::valid_id;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub const MAX_BANKS: usize = 512;
pub const MAX_STORE_BYTES: u64 = 512 * BANK_BYTES as u64;
static SERIAL: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    InvalidPath,
    InvalidPatch,
    Capacity,
    Exists,
    Identity,
    Index,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub checksum: u64,
    pub voices: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceInfo {
    pub id: String,
    pub checksum: u64,
    pub index: usize,
    pub name: String,
    /// Zero-based Yamaha algorithm number.
    pub algorithm: u8,
}

pub fn name(patch: &FmPatch) -> String {
    patch
        .name()
        .into_iter()
        .flatten()
        .map(|&b| {
            if (32..=126).contains(&b) {
                char::from(b)
            } else {
                '?'
            }
        })
        .collect::<String>()
        .trim_end()
        .to_owned()
}

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

pub fn read(path: &Path) -> Result<Vec<u8>, Error> {
    let meta = fs::symlink_metadata(path).map_err(Error::Io)?;
    if !meta.file_type().is_file() {
        return Err(Error::InvalidPath);
    }
    if meta.len() > BANK_BYTES as u64 {
        return Err(Error::Capacity);
    }
    let mut data = Vec::new();
    File::open(path)
        .map_err(Error::Io)?
        .take(BANK_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .map_err(Error::Io)?;
    if data.len() > BANK_BYTES {
        return Err(Error::Capacity);
    }
    Ok(data)
}

pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn open(root: &Path) -> Result<Self, Error> {
        fs::create_dir_all(root).map_err(Error::Io)?;
        if !fs::symlink_metadata(root)
            .map_err(Error::Io)?
            .file_type()
            .is_dir()
        {
            return Err(Error::InvalidPath);
        }
        Ok(Self {
            root: root.canonicalize().map_err(Error::Io)?,
        })
    }

    fn path(&self, id: &str) -> Result<PathBuf, Error> {
        if !valid_id(id) {
            return Err(Error::InvalidPath);
        }
        Ok(self.root.join(format!("{id}.syx")))
    }

    fn entries(&self) -> Result<Vec<(String, u64)>, Error> {
        let mut entries = Vec::new();
        let mut total = 0;
        for entry in fs::read_dir(&self.root).map_err(Error::Io)? {
            let path = entry.map_err(Error::Io)?.path();
            if path.extension().and_then(|s| s.to_str()) != Some("syx") {
                continue;
            }
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| valid_id(s))
                .ok_or(Error::InvalidPath)?;
            let meta = fs::symlink_metadata(&path).map_err(Error::Io)?;
            if !meta.file_type().is_file() {
                return Err(Error::InvalidPath);
            }
            total += meta.len();
            if meta.len() > BANK_BYTES as u64
                || total > MAX_STORE_BYTES
                || entries.len() >= MAX_BANKS
            {
                return Err(Error::Capacity);
            }
            entries.push((id.to_owned(), meta.len()));
        }
        entries.sort_unstable();
        Ok(entries)
    }

    pub fn import(&self, id: &str, source: &Path) -> Result<Entry, Error> {
        self.install(id, &read(source)?)
    }

    pub fn install(&self, id: &str, bytes: &[u8]) -> Result<Entry, Error> {
        let dest = self.path(id)?;
        let library = sysex::Library::parse(bytes).map_err(|_| Error::InvalidPatch)?;
        let entries = self.entries()?;
        if entries.iter().any(|(key, _)| key == id) {
            return Err(Error::Exists);
        }
        if entries.len() >= MAX_BANKS
            || entries.iter().map(|(_, size)| size).sum::<u64>() + bytes.len() as u64
                > MAX_STORE_BYTES
        {
            return Err(Error::Capacity);
        }
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let temp = self
            .root
            .join(format!(".fm-{}-{serial}", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(Error::Io)?;
        let result = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = result.and_then(|()| fs::hard_link(&temp, &dest));
        let _ = fs::remove_file(temp);
        match result {
            Ok(()) => Ok(Entry {
                id: id.into(),
                checksum: checksum(bytes),
                voices: library.count(),
            }),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(Error::Exists),
            Err(e) => Err(Error::Io(e)),
        }
    }

    pub fn list(&self) -> Result<Vec<Entry>, Error> {
        self.entries()?
            .into_iter()
            .map(|(id, _)| {
                let bytes = read(&self.path(&id)?)?;
                let library = sysex::Library::parse(&bytes).map_err(|_| Error::InvalidPatch)?;
                Ok(Entry {
                    id,
                    checksum: checksum(&bytes),
                    voices: library.count(),
                })
            })
            .collect()
    }

    pub fn search(&self, query: &str) -> Result<Vec<VoiceInfo>, Error> {
        if query.len() > 64 {
            return Err(Error::Capacity);
        }
        let query = query.to_ascii_lowercase();
        let mut results = Vec::new();
        for (id, _) in self.entries()? {
            let bytes = read(&self.path(&id)?)?;
            let hash = checksum(&bytes);
            let library = sysex::Library::parse(&bytes).map_err(|_| Error::InvalidPatch)?;
            for index in 0..library.count() {
                let patch = library.voice(index).ok_or(Error::InvalidPatch)?;
                let name = name(&patch);
                if id.contains(&query) || name.to_ascii_lowercase().contains(&query) {
                    let algorithm = *patch.bytes().get(134).ok_or(Error::InvalidPatch)?;
                    results.push(VoiceInfo {
                        id: id.clone(),
                        checksum: hash,
                        index,
                        name,
                        algorithm,
                    });
                }
            }
        }
        Ok(results)
    }

    /// Check exact imported identity on every resolution. FNV-1a is a
    /// corruption detector, not cryptographic authentication.
    pub fn resolve(&self, id: &str, expected: u64, index: usize) -> Result<FmPatch, Error> {
        let bytes = read(&self.path(id)?)?;
        if checksum(&bytes) != expected {
            return Err(Error::Identity);
        }
        sysex::Library::parse(&bytes)
            .map_err(|_| Error::InvalidPatch)?
            .voice(index)
            .ok_or(Error::Index)
    }
}
