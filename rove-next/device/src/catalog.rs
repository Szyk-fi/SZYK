//! Where the device keeps installed cartridges, and first-run seeding of the
//! starter set that ships in `rove-next/cartridges/`.
use rove_runtime::{
    cartridge_store::{read_package, Error as StoreError, Store},
    registry::Registry,
};
use std::path::{Path, PathBuf};

/// The starter packages that ship with the workspace.
pub fn bundled_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../cartridges")
}

/// Per-user store, separate from the Mac lab's so the two never fight over
/// one directory. `ROVE_DEVICE_STORE` overrides it (tests, the board image).
pub fn default_store() -> PathBuf {
    if let Some(path) = std::env::var_os("ROVE_DEVICE_STORE") {
        return PathBuf::from(path);
    }
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/ROVE Next Device/store")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map_or_else(|| home.join(".local/share"), PathBuf::from)
            .join("rove-next-device/store")
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Seeded {
    pub installed: usize,
    pub present: usize,
    /// Files that failed validation. They are reported, never launched.
    pub rejected: Vec<String>,
}

/// Install every valid bundled release that is not in the store yet.
/// Existing releases are immutable and left alone.
pub fn seed(registry: &Registry, store: &Store, from: &Path) -> std::io::Result<Seeded> {
    let mut result = Seeded::default();
    let mut paths: Vec<_> = std::fs::read_dir(from)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("roveapp"))
        .collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let outcome = read_package(registry, &path).and_then(|p| store.install(registry, &p));
        match outcome {
            Ok(()) => result.installed += 1,
            Err(StoreError::AlreadyInstalled) => result.present += 1,
            Err(_) => result.rejected.extend(name),
        }
    }
    Ok(result)
}
