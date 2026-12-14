//! Immutable installed cartridge releases, in a caller-selected trusted directory.
//! All file operations are control-plane only; no package-provided paths.
use crate::{
    cartridge::{Cartridge, Error as PackageError, MAX_BYTES},
    registry::Registry,
};
use rove_sdk::app::valid_id;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static TEMP: AtomicU64 = AtomicU64::new(0);
const MAX_RELEASES: usize = 1024;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Package(PackageError),
    InvalidPath,
    IdentityMismatch,
    Capacity,
    AlreadyInstalled,
}

pub fn read_package(registry: &Registry, path: &Path) -> Result<Cartridge, Error> {
    let metadata = fs::symlink_metadata(path).map_err(Error::Io)?;
    if !metadata.file_type().is_file() {
        return Err(Error::InvalidPath);
    }
    let file = File::open(path).map_err(Error::Io)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(Error::Io)?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::Package(PackageError::TooLarge));
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::Package(PackageError::Format))?;
    Cartridge::decode(registry, text).map_err(Error::Package)
}

fn filename(id: &str, release: u32) -> Result<String, Error> {
    if !valid_id(id) || release == 0 {
        return Err(Error::InvalidPath);
    }
    Ok(format!("{id}-{release}.roveapp"))
}

pub struct Store {
    root: PathBuf,
}

impl Store {
    /// The caller controls this directory. This is not a security boundary
    /// against a concurrent hostile process with write access to the store.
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

    /// Validate again against this host registry before publishing an immutable
    /// release. A same-directory hard link publishes without overwriting.
    /// No power-loss durability or concurrent multi-process quota guarantee.
    pub fn install(&self, registry: &Registry, package: &Cartridge) -> Result<(), Error> {
        let text = package.encode();
        let package = Cartridge::decode(registry, &text).map_err(Error::Package)?;
        let destination = self.root.join(filename(package.id(), package.release())?);
        if destination.symlink_metadata().is_ok() {
            return Err(Error::AlreadyInstalled);
        }
        if self.list(registry)?.len() >= MAX_RELEASES {
            return Err(Error::Capacity);
        }
        let id = TEMP.fetch_add(1, Ordering::Relaxed);
        let temp = self
            .root
            .join(format!(".incoming-{}-{id}", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(Error::Io)?;
        let result = file
            .write_all(text.as_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        let result = result.and_then(|()| fs::hard_link(&temp, &destination));
        let _ = fs::remove_file(&temp);
        match result {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                Err(Error::AlreadyInstalled)
            }
            Err(error) => Err(Error::Io(error)),
        }
    }

    pub fn get(&self, registry: &Registry, id: &str, release: u32) -> Result<Cartridge, Error> {
        let package = read_package(registry, &self.root.join(filename(id, release)?))?;
        if package.id() != id || package.release() != release {
            return Err(Error::IdentityMismatch);
        }
        Ok(package)
    }

    /// Releases are listed separately in deterministic identity/version order.
    /// Invalid cartridge files are reported, never silently launched.
    pub fn list(&self, registry: &Registry) -> Result<Vec<Cartridge>, Error> {
        let mut packages = Vec::new();
        for entry in fs::read_dir(&self.root).map_err(Error::Io)? {
            let path = entry.map_err(Error::Io)?.path();
            if path.extension().and_then(|s| s.to_str()) != Some("roveapp") {
                continue;
            }
            if packages.len() >= MAX_RELEASES {
                return Err(Error::Capacity);
            }
            let package = read_package(registry, &path)?;
            if path.file_name().and_then(|s| s.to_str())
                != Some(filename(package.id(), package.release())?.as_str())
            {
                return Err(Error::IdentityMismatch);
            }
            packages.push(package);
        }
        packages.sort_unstable_by(|a, b| (a.id(), a.release()).cmp(&(b.id(), b.release())));
        Ok(packages)
    }

    /// Explicit removal of a release. Does not touch user presets or projects.
    pub fn remove(&self, registry: &Registry, id: &str, release: u32) -> Result<(), Error> {
        self.get(registry, id, release)?;
        fs::remove_file(self.root.join(filename(id, release)?)).map_err(Error::Io)
    }
}
