//! Versioned, bounded text presets. Parsing never mutates an existing instance.
use crate::registry::{Registry, RegistryError, State};
use std::collections::BTreeSet;
use std::fmt::Write as _;

const MAGIC: &str = "ROVE-PRESET 1";
const MAX_BYTES: usize = 32768;

#[derive(Debug, PartialEq, Eq)]
pub enum PresetError {
    Format,
    TooLarge,
    Version,
    Duplicate,
    Missing,
    Registry(RegistryError),
}

pub fn encode(state: &State) -> String {
    let descriptor = state.descriptor();
    let mut out = format!("{MAGIC}\n{} {}\n", descriptor.id, descriptor.version);
    for (key, value) in state.values() {
        // String's fmt::Write implementation cannot fail.
        let _ = writeln!(&mut out, "{key}={value}");
    }
    out
}

pub fn decode(registry: &Registry, text: &str) -> Result<State, PresetError> {
    if text.len() > MAX_BYTES {
        return Err(PresetError::TooLarge);
    }
    let mut lines = text.lines();
    if lines.next() != Some(MAGIC) {
        return Err(PresetError::Format);
    }
    let (id, version) = lines
        .next()
        .and_then(|line| line.split_once(' '))
        .ok_or(PresetError::Format)?;
    let version = version.parse::<u32>().map_err(|_| PresetError::Format)?;
    let mut state = registry.defaults(id).map_err(PresetError::Registry)?;
    if version != state.descriptor().version {
        return Err(PresetError::Version);
    }
    let mut seen = BTreeSet::new();
    for line in lines {
        let (key, value) = line.split_once('=').ok_or(PresetError::Format)?;
        if !seen.insert(key) {
            return Err(PresetError::Duplicate);
        }
        let value = value.parse::<f32>().map_err(|_| PresetError::Format)?;
        state.set(key, value).map_err(PresetError::Registry)?;
    }
    if seen.len() != state.descriptor().controls.len() {
        return Err(PresetError::Missing);
    }
    Ok(state)
}
