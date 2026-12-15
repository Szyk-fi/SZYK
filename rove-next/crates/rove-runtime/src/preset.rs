//! Versioned, bounded text presets. Parsing never mutates an existing instance.
use crate::registry::{Registry, RegistryError, State};
use std::collections::BTreeSet;
use std::fmt::Write as _;

const MAGIC: &str = "ROVE-PRESET 1";
const MAGIC_PROGRAM: &str = "ROVE-PRESET 2";
const MAGIC_BANK: &str = "ROVE-PRESET 3";
const MAGIC_FM_BANK: &str = "ROVE-PRESET 4";
const MAGIC_WORD: &str = "ROVE-PRESET 5";
const MAGIC_WAVE: &str = "ROVE-PRESET 6";
const MAGIC_PHRASE: &str = "ROVE-PRESET 7";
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
    let magic = if let Some(bank) = state.bank_source() {
        if crate::wave_asset::Kind::for_engine(descriptor.id).is_some() {
            MAGIC_WAVE
        } else if crate::speech_word::supports(descriptor.id) {
            if crate::speech_word::is_phrase(bank) {
                MAGIC_PHRASE
            } else {
                MAGIC_WORD
            }
        } else if crate::fm_bank::supports(descriptor.id) {
            MAGIC_FM_BANK
        } else {
            MAGIC_BANK
        }
    } else if state.program_source().is_some() {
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
    if let Some(bank) = state.bank_source() {
        out.push_str("bank\n");
        out.push_str(bank);
    }
    out
}

pub fn decode(registry: &Registry, text: &str) -> Result<State, PresetError> {
    if text.len() > MAX_BYTES {
        return Err(PresetError::TooLarge);
    }
    let (body, program, bank, magic) = if text.starts_with("ROVE-PRESET 2\n") {
        let (body, program) = text.split_once("\ndsp\n").ok_or(PresetError::Format)?;
        (body, Some(program), None, MAGIC_PROGRAM)
    } else if text.starts_with("ROVE-PRESET 7\n") {
        let (body, bank) = text.split_once("\nbank\n").ok_or(PresetError::Format)?;
        (body, None, Some(bank), MAGIC_PHRASE)
    } else if text.starts_with("ROVE-PRESET 6\n") {
        let (body, bank) = text.split_once("\nbank\n").ok_or(PresetError::Format)?;
        (body, None, Some(bank), MAGIC_WAVE)
    } else if text.starts_with("ROVE-PRESET 5\n") {
        let (body, bank) = text.split_once("\nbank\n").ok_or(PresetError::Format)?;
        (body, None, Some(bank), MAGIC_WORD)
    } else if text.starts_with("ROVE-PRESET 4\n") {
        let (body, bank) = text.split_once("\nbank\n").ok_or(PresetError::Format)?;
        (body, None, Some(bank), MAGIC_FM_BANK)
    } else if text.starts_with("ROVE-PRESET 3\n") {
        let (body, bank) = text.split_once("\nbank\n").ok_or(PresetError::Format)?;
        (body, None, Some(bank), MAGIC_BANK)
    } else {
        (text, None, None, MAGIC)
    };
    let mut lines = body.lines();
    if lines.next() != Some(magic) {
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
    let sample = state.descriptor().id == crate::sample_app::ID;
    let fm = crate::fm_bank::supports(state.descriptor().id);
    let word = crate::speech_word::supports(state.descriptor().id);
    let wave = crate::wave_asset::Kind::for_engine(state.descriptor().id).is_some();
    if sample != (magic == MAGIC_BANK)
        || (magic == MAGIC_FM_BANK && !fm)
        || (matches!(magic, MAGIC_WORD | MAGIC_PHRASE) && !word)
        || (bank.is_some_and(crate::speech_word::is_phrase) != (magic == MAGIC_PHRASE))
        || (magic == MAGIC_WAVE && !wave)
    {
        return Err(PresetError::Format);
    }
    if let Some(bank) = bank {
        state = state.with_bank(bank).map_err(PresetError::Registry)?;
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
