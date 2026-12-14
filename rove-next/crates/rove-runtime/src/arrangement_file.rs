//! Bounded, create-only publication of an arrangement.
use crate::{
    arrangement::{Arrangement, Error, MAX_BYTES},
    cartridge_store::Store,
    registry::Registry,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

static TEMP: AtomicU64 = AtomicU64::new(0);

pub fn load(registry: &Registry, store: &Store, path: &Path) -> Result<Arrangement, Error> {
    if !fs::symlink_metadata(path)
        .map_err(Error::Io)?
        .file_type()
        .is_file()
    {
        return Err(Error::Format);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(Error::Io)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(Error::Io)?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::Capacity);
    }
    Arrangement::decode(
        registry,
        store,
        std::str::from_utf8(&bytes).map_err(|_| Error::Format)?,
    )
}

pub fn save_new(
    registry: &Registry,
    store: &Store,
    arrangement: &Arrangement,
    path: &Path,
) -> Result<(), Error> {
    arrangement.validate(registry, store)?;
    let text = arrangement.encode()?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let id = TEMP.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".rove-arrangement-{}-{id}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(Error::Io)?;
    let result = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::hard_link(&temp, path));
    let _ = fs::remove_file(temp);
    result.map_err(Error::Io)
}
