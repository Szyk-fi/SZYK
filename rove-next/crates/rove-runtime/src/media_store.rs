//! Trusted media store: immutable named assets, verified before use.
//! No cartridge paths or callback filesystem operations.
use rove_audio::sample::{self, Sample, MAX_WAV_BYTES};
use rove_sdk::app::valid_id;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub const MAX_ASSETS: usize = 1024;
pub const MAX_STORE_BYTES: u64 = 512 * 1024 * 1024;
static TEMP: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Sample(sample::Error),
    InvalidPath,
    Capacity,
    AlreadyInstalled,
    Identity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub id: String,
    pub bytes: usize,
    /// FNV-1a checksum for accidental corruption detection, not authentication.
    pub checksum: u64,
    pub rate: u32,
    pub frames: usize,
}

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

pub fn read_wav(path: &Path) -> Result<Vec<u8>, Error> {
    let meta = fs::symlink_metadata(path).map_err(Error::Io)?;
    if !meta.file_type().is_file() {
        return Err(Error::InvalidPath);
    }
    if meta.len() > MAX_WAV_BYTES as u64 {
        return Err(Error::Capacity);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(Error::Io)?
        .take(MAX_WAV_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(Error::Io)?;
    if bytes.len() > MAX_WAV_BYTES {
        return Err(Error::Capacity);
    }
    Ok(bytes)
}

fn inspect(id: &str, bytes: &[u8]) -> Result<(Asset, Sample), Error> {
    let sample = sample::decode(bytes).map_err(Error::Sample)?;
    let asset = Asset {
        id: id.into(),
        bytes: bytes.len(),
        checksum: checksum(bytes),
        rate: sample.rate(),
        frames: sample.frames().len(),
    };
    Ok((asset, sample))
}

pub struct MediaStore {
    root: PathBuf,
}

impl MediaStore {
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
        Ok(self.root.join(format!("{id}.wav")))
    }

    fn entries(&self) -> Result<Vec<(String, u64)>, Error> {
        let mut entries = Vec::new();
        let mut total = 0;
        for entry in fs::read_dir(&self.root).map_err(Error::Io)? {
            let path = entry.map_err(Error::Io)?.path();
            if path.extension().and_then(|s| s.to_str()) != Some("wav") {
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
            if meta.len() > MAX_WAV_BYTES as u64
                || total > MAX_STORE_BYTES
                || entries.len() >= MAX_ASSETS
            {
                return Err(Error::Capacity);
            }
            entries.push((id.to_owned(), meta.len()));
        }
        entries.sort_unstable();
        Ok(entries)
    }

    pub fn list(&self) -> Result<Vec<Asset>, Error> {
        self.entries()?
            .into_iter()
            .map(|(id, _)| self.inspect(&id))
            .collect()
    }

    pub fn inspect(&self, id: &str) -> Result<Asset, Error> {
        let bytes = read_wav(&self.path(id)?)?;
        inspect(id, &bytes).map(|(asset, _)| asset)
    }

    pub fn resolve(&self, id: &str, expected: u64) -> Result<Sample, Error> {
        let bytes = read_wav(&self.path(id)?)?;
        if checksum(&bytes) != expected {
            return Err(Error::Identity);
        }
        sample::decode(&bytes).map_err(Error::Sample)
    }

    /// Validate the exact imported bytes and publish create-only.
    /// Quotas assume a single trusted writer; no hostile concurrent-write guarantee.
    pub fn import(&self, id: &str, source: &Path) -> Result<Asset, Error> {
        let destination = self.path(id)?;
        if destination.symlink_metadata().is_ok() {
            return Err(Error::AlreadyInstalled);
        }
        let bytes = read_wav(source)?;
        let (asset, _) = inspect(id, &bytes)?;
        let entries = self.entries()?;
        if entries.len() >= MAX_ASSETS
            || entries.iter().map(|(_, len)| len).sum::<u64>() + bytes.len() as u64
                > MAX_STORE_BYTES
        {
            return Err(Error::Capacity);
        }
        let serial = TEMP.fetch_add(1, Ordering::Relaxed);
        let temp = self
            .root
            .join(format!(".media-{}-{serial}", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(Error::Io)?;
        let result = file.write_all(&bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = result.and_then(|()| fs::hard_link(&temp, &destination));
        let _ = fs::remove_file(temp);
        match result {
            Ok(()) => Ok(asset),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(Error::AlreadyInstalled),
            Err(e) => Err(Error::Io(e)),
        }
    }
}
