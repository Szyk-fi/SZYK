//! User presets are separate from immutable installed cartridge releases.
use crate::{
    cartridge::Cartridge,
    preset::{self, PresetError},
    registry::{Registry, State},
};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

const MAGIC: &str = "ROVE-CARTRIDGE-PRESET 1";
const MAX_BYTES: usize = 65536;
static TEMP: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum Error {
    Format,
    Incompatible,
    InvalidControl,
    TooLarge,
    Preset(PresetError),
    Io(io::Error),
}

/// Build a complete validated state from the release's factory settings.
/// The provided normalized overrides are unique and bounded.
pub fn from_controls(package: &Cartridge, controls: &[(&str, f32)]) -> Result<State, Error> {
    let mut state = package.launch();
    let mut seen = BTreeSet::new();
    for &(key, value) in controls {
        if !seen.insert(key) || !(0.0..=1.0).contains(&value) {
            return Err(Error::InvalidControl);
        }
        let p = state
            .descriptor()
            .control(key)
            .ok_or(Error::InvalidControl)?
            .parameter;
        let value = p
            .from_normalized(value)
            .map_err(|_| Error::InvalidControl)?;
        state.set(key, value).map_err(|_| Error::InvalidControl)?;
    }
    Ok(state)
}

fn compatible(package: &Cartridge, state: &State) -> bool {
    let expected = package.launch();
    state.descriptor().id == expected.descriptor().id
        && state.descriptor().version == expected.descriptor().version
        && state.program_source() == expected.program_source()
        && state.bank_source() == expected.bank_source()
}

pub fn encode(package: &Cartridge, state: &State) -> Result<String, Error> {
    if !compatible(package, state) {
        return Err(Error::Incompatible);
    }
    let text = format!(
        "{MAGIC}\nid {}\nrelease {}\n{}",
        package.id(),
        package.release(),
        preset::encode(state)
    );
    if text.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    Ok(text)
}

pub fn decode(registry: &Registry, package: &Cartridge, text: &str) -> Result<State, Error> {
    if text.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let mut lines = text.splitn(4, '\n');
    if lines.next() != Some(MAGIC) {
        return Err(Error::Format);
    }
    let id = lines
        .next()
        .and_then(|s| s.strip_prefix("id "))
        .ok_or(Error::Format)?;
    let release: u32 = lines
        .next()
        .and_then(|s| s.strip_prefix("release "))
        .ok_or(Error::Format)?
        .parse()
        .map_err(|_| Error::Format)?;
    if id != package.id() || release != package.release() {
        return Err(Error::Incompatible);
    }
    let state =
        preset::decode(registry, lines.next().ok_or(Error::Format)?).map_err(Error::Preset)?;
    if !compatible(package, &state) {
        return Err(Error::Incompatible);
    }
    Ok(state)
}

pub fn load(registry: &Registry, package: &Cartridge, path: &Path) -> Result<State, Error> {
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
        return Err(Error::TooLarge);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::Format)?;
    decode(registry, package, text)
}

/// Save a new file without replacing an existing path, even a symlink.
/// Publish only after writing and syncing the entire validated preset.
/// The destination directory is selected by the user, not package content.
pub fn save_new(package: &Cartridge, state: &State, path: &Path) -> Result<(), Error> {
    let text = encode(package, state)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let id = TEMP.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".rove-preset-{}-{id}.tmp", std::process::id()));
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
