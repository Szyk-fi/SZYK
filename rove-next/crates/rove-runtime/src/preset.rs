//! Versioned, bounded text presets. Parsing never mutates an existing instance.
use crate::registry::{Registry, RegistryError, State};
use std::collections::BTreeSet;
use std::fmt::Write as _;

const MAGIC: &str = "ROVE-PRESET 1";
const MAGIC_PROGRAM: &str = "ROVE-PRESET 2";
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
    let magic = if state.program_source().is_some() {
        MAGIC_PROGRAM
    } else {
        MAGIC
    };
    let mut out = format!("{magic}\n{} {}\n", descriptor.id, descriptor.version);
    for (key, value) in state.values() {
        // String's fmt::Write implementation cannot fail.
        let _ = writeln!(&mut out, "{key}={value}");
    }
    if let Some(program) = state.program_source() {
        out.push_str("dsp\n");
        out.push_str(program);
    }
    out
}

pub fn decode(registry: &Registry, text: &str) -> Result<State, PresetError> {
    if text.len() > MAX_BYTES {
        return Err(PresetError::TooLarge);
    }
    let (body, program) = if text.starts_with("ROVE-PRESET 2\n") {
        let (body, program) = text.split_once("\ndsp\n").ok_or(PresetError::Format)?;
        (body, Some(program))
    } else {
        (text, None)
    };
    let mut lines = body.lines();
    if lines.next()
        != Some(if program.is_some() {
            MAGIC_PROGRAM
        } else {
            MAGIC
        })
    {
        return Err(PresetError::Format);
    }
    let (id, version) = lines
        .next()
        .and_then(|line| line.split_once(' '))
        .ok_or(PresetError::Format)?;
    let version = version.parse::<u32>().map_err(|_| PresetError::Format)?;
    let mut state = registry.defaults(id).map_err(PresetError::Registry)?;
    if state.program_source().is_some() != program.is_some() {
        return Err(PresetError::Format);
    }
    if let Some(program) = program {
        state = state.with_program(program).map_err(PresetError::Registry)?;
    }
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
