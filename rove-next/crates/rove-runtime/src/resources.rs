//! Static admission accounting for interpreted DSP, not measured CPU or RAM.
//! Trusted builtin processors are separately bounded by existing node limits.
use crate::{cartridge::Cartridge, registry::State};
use rove_audio::program::Program;

/// Provisional per-host/per-graph interpreter instruction budget per stereo
/// frame. This is a conservative policy, not a measured deadline guarantee.
pub const MAX_PROGRAM_INSTRUCTIONS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidProgram,
    Budget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub interpreted: bool,
    pub audio_input: bool,
    pub audio_output: bool,
    pub note_input: bool,
    pub signal_inputs: usize,
    pub signal_outputs: usize,
    pub controls: usize,
    pub actions: usize,
    pub program_instructions: usize,
}

pub fn instructions(state: &State) -> Result<usize, Error> {
    state.program_source().map_or(Ok(0), |source| {
        Program::decode(source)
            .map(|program| program.instruction_count())
            .map_err(|_| Error::InvalidProgram)
    })
}

/// Check before instantiating any candidate engine; caller chooses the states
/// that would be active in the resulting execution plan.
pub fn admit<'a>(states: impl IntoIterator<Item = &'a State>) -> Result<usize, Error> {
    let mut total = 0;
    for state in states {
        total += instructions(state)?;
        if total > MAX_PROGRAM_INSTRUCTIONS {
            return Err(Error::Budget);
        }
    }
    Ok(total)
}

/// Derived from the validated engine and UI; a package cannot self-grant
/// filesystem, network, process, or native-code access.
pub fn capabilities(package: &Cartridge) -> Result<Capabilities, Error> {
    let state = package.launch();
    let descriptor = state.descriptor();
    let ports = state.signal_ports();
    Ok(Capabilities {
        interpreted: state.program_source().is_some(),
        audio_input: descriptor.audio_input,
        audio_output: ports.is_none(),
        note_input: descriptor.note_input,
        signal_inputs: ports.map_or(0, |p| p.inputs.len()),
        signal_outputs: ports.map_or(0, |p| p.outputs.len()),
        controls: descriptor.controls.len(),
        actions: package.ui().map_or(0, |ui| ui.actions().len()),
        program_instructions: instructions(&state)?,
    })
}

/// Explicit reservations for virtual-device resources, not measured process RSS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reservation {
    pub ram_bytes: u64,
    pub gpu_bytes: u64,
    pub instructions_per_frame: usize,
}

impl Reservation {
    /// Transactional admission: overflow and over-budget requests are rejected.
    pub fn reserve(&mut self, request: Self) -> Result<(), Error> {
        let candidate = Self {
            ram_bytes: self
                .ram_bytes
                .checked_add(request.ram_bytes)
                .ok_or(Error::Budget)?,
            gpu_bytes: self
                .gpu_bytes
                .checked_add(request.gpu_bytes)
                .ok_or(Error::Budget)?,
            instructions_per_frame: self
                .instructions_per_frame
                .checked_add(request.instructions_per_frame)
                .ok_or(Error::Budget)?,
        };
        if candidate.ram_bytes > rove_core::device::RAM_BYTES
            || candidate.gpu_bytes > rove_core::device::GPU_LAB_BYTES
            || candidate.gpu_bytes > candidate.ram_bytes
            || candidate.instructions_per_frame > MAX_PROGRAM_INSTRUCTIONS
        {
            return Err(Error::Budget);
        }
        *self = candidate;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reservations_are_transactional() {
        let mut used = Reservation::default();
        let request = Reservation {
            ram_bytes: rove_core::device::RAM_BYTES,
            gpu_bytes: rove_core::device::GPU_LAB_BYTES,
            instructions_per_frame: MAX_PROGRAM_INSTRUCTIONS,
        };
        assert_eq!(used.reserve(request), Ok(()));
        assert_eq!(used.reserve(request), Err(Error::Budget));
        assert_eq!(used, request);
        assert_eq!(
            used.reserve(Reservation {
                ram_bytes: u64::MAX,
                ..Reservation::default()
            }),
            Err(Error::Budget)
        );
        assert_eq!(used, request);
    }
}
