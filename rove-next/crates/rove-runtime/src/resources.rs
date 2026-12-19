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

/// A voice patch runs native blocks, not interpreted instructions.
fn interpreted_source(state: &State) -> Option<&str> {
    state
        .program_source()
        .filter(|_| state.descriptor().id != crate::patch_app::ID)
}

pub fn instructions(state: &State) -> Result<usize, Error> {
    interpreted_source(state).map_or(Ok(0), |source| {
        Program::decode(source)
            .map(|program| program.instruction_count())
            .map_err(|_| Error::InvalidProgram)
    })
}

/// Check before instantiating any candidate engine; caller chooses the states
/// that would be active in the resulting execution plan.
pub fn admit<'a>(states: impl IntoIterator<Item = &'a State>) -> Result<usize, Error> {
    Ok(account(states)?.instructions_per_frame)
}

/// Account for active interpreted engines using the common reservation policy.
/// Includes logical active state, interpreter and selected native buffers.
/// Sample banks reserve their maximum decoded payload, not measured usage.
pub fn account<'a>(states: impl IntoIterator<Item = &'a State>) -> Result<Reservation, Error> {
    let mut total = Reservation::default();
    for state in states {
        total.reserve(Reservation {
            ram_bytes: state_payload_bytes(state)
                .checked_add(interpreter_payload_bytes(state)?)
                .and_then(|bytes| bytes.checked_add(native_buffer_bytes(state)))
                .ok_or(Error::Budget)?,
            instructions_per_frame: instructions(state)?,
            ..Reservation::default()
        })?;
    }
    Ok(total)
}

/// Known fixed native buffer payload at the target rate; other allocations
/// are not yet included. Uses the same sizing constants as preparation.
pub fn native_buffer_bytes(state: &State) -> u64 {
    let rate = rove_core::device::AUDIO_RATE;
    match state.descriptor().id {
        "adsr" => rove_audio::legacy_adsr::buffer_bytes(),
        id if rove_audio::effect_adapter::Effect::from_id(id).is_some() => {
            rove_audio::effect_adapter::Effect::from_id(id)
                .map_or(0, rove_audio::effect_adapter::Adapter::native_buffer_bytes)
        }
        id if rove_audio::control_adapter::ControlKind::from_id(id).is_some() => {
            rove_audio::control_adapter::ControlKind::from_id(id)
                .map_or(0, rove_audio::control_adapter::Adapter::native_buffer_bytes)
        }
        id if rove_audio::instrument_adapter::InstrumentKind::from_id(id).is_some() => {
            rove_audio::instrument_adapter::InstrumentKind::from_id(id).map_or(
                0,
                rove_audio::instrument_adapter::Adapter::native_buffer_bytes,
            )
        }
        crate::clock_lens_app::ID => {
            std::mem::size_of::<rove_audio::clock_lens::ClockLens>() as u64
        }
        crate::noise_percussion_app::ID => {
            std::mem::size_of::<rove_audio::noise_percussion::NoisePercussion>() as u64
        }
        crate::ladder_app::ID => {
            std::mem::size_of::<rove_audio::ladder_effect::LadderEffect>() as u64
        }
        crate::digital_texture_app::ID => {
            std::mem::size_of::<rove_audio::digital_texture::DigitalTexture>() as u64
        }
        crate::hold_lab_app::ID => std::mem::size_of::<rove_audio::hold_lab::HoldLab>() as u64,
        crate::yarns_app::ID => std::mem::size_of::<rove_audio::chord_motion::ChordMotion>() as u64,
        crate::streams_app::ID => {
            std::mem::size_of::<rove_audio::control_flux::ControlFlux>() as u64
        }
        crate::classic_tide_app::ID => {
            std::mem::size_of::<rove_audio::classic_tide::ClassicTide>() as u64
        }
        crate::marbles_app::ID => {
            std::mem::size_of::<rove_audio::random_motion::RandomMotion>() as u64
        }
        crate::frames_app::ID => std::mem::size_of::<rove_audio::frame_morph::FrameMorph>() as u64,
        crate::peaks_app::ID => std::mem::size_of::<rove_audio::dual_lfo::DualLfo>() as u64,
        crate::stages_app::ID => {
            std::mem::size_of::<rove_audio::segment_envelope::SegmentEnvelope>() as u64
        }
        crate::braids_app::ID => {
            std::mem::size_of::<rove_audio::braids_instrument::Instrument>() as u64
        }
        crate::quad_ramp_app::ID | crate::quad_ramp_app::SLOPE_ID => {
            std::mem::size_of::<rove_audio::quad_ramp::QuadRamp>() as u64
        }
        "stereo_delay" => rove_audio::stereo_delay::buffer_bytes(rate),
        crate::looper_app::ID => rove_audio::looper::buffer_bytes(rate),
        crate::looper_app::CLIPS_ID => rove_audio::looper::buffer_bytes_for(
            rate,
            crate::looper_app::CLIP_COUNT,
            crate::looper_app::CLIP_SECONDS,
        ),
        // Tracks are loaded later and owned by the deck screen's library.
        crate::dj_app::ID => std::mem::size_of::<rove_audio::dj::Dj>() as u64,
        crate::texture_app::ID => {
            rove_audio::texture_effect::capture_bytes(rate)
                + rove_audio::diffusion::buffer_bytes(rate)
        }
        "stereo_reverb" => rove_audio::reverb::buffer_bytes(rate),
        "spectral_effect" => rove_audio::spectral_effect::buffer_bytes(),
        "string_instrument" => rove_audio::string_instrument::buffer_bytes(rate),
        "modal_instrument" => rove_audio::modal_instrument::buffer_bytes(),
        crate::cross_mod_app::ID => std::mem::size_of::<rove_audio::cross_mod::CrossMod>() as u64,
        crate::grain_app::CLOUD_ID | crate::grain_app::BEAD_ID => {
            rove_audio::grain_effect::buffer_bytes(rate)
        }
        crate::elements_app::ID => {
            std::mem::size_of::<rove_audio::elements_instrument::Instrument>() as u64
        }
        crate::rings_app::ID => {
            std::mem::size_of::<rove_audio::rings_instrument::Instrument>() as u64
        }
        crate::plaits_va_app::ID
        | crate::plaits_va_app::FM_ID
        | crate::plaits_va_app::PD_ID
        | crate::plaits_va_app::WS_ID
        | crate::plaits_va_app::ADD_ID
        | crate::plaits_va_app::GRAIN_ID
        | crate::plaits_va_app::WT_ID
        | crate::plaits_va_app::CHORD_ID
        | crate::plaits_va_app::STRINGS_ID
        | crate::plaits_va_app::CHIP_ID
        | crate::plaits_va_app::SWARM_ID
        | crate::plaits_va_app::NOISE_ID
        | crate::plaits_va_app::PARTICLE_ID
        | crate::plaits_va_app::MODAL_ID
        | crate::plaits_va_app::PHYSICAL_STRING_ID
        | crate::plaits_va_app::BASS_DRUM_ID
        | crate::plaits_va_app::SNARE_ID
        | crate::plaits_va_app::HAT_ID
        | crate::plaits_va_app::VCF_ID
        | crate::plaits_va_app::TERRAIN_ID
        | crate::plaits_va_app::SPEECH_ID
        | crate::plaits_va_app::SIX_BASS_ID
        | crate::plaits_va_app::SIX_KEYS_ID
        | crate::plaits_va_app::SIX_TEXTURE_ID => {
            crate::plaits_va_app::model_for_id(state.descriptor().id)
                .map_or(0, rove_audio::plaits_va::Instrument::buffer_bytes)
        }
        crate::sample_app::ID => sample_bank_reservation_bytes(),
        _ => 0,
    }
}

/// Conservative reservation before media resolution; independent of asset paths.
pub fn sample_bank_reservation_bytes() -> u64 {
    use rove_audio::sample::Sample;
    use rove_audio::sample_player::{SamplePlayer, Zone, MAX_BANK_FRAMES, MAX_ZONES};
    (MAX_BANK_FRAMES * std::mem::size_of::<[f32; 2]>()
        + MAX_ZONES * (std::mem::size_of::<Sample>() + std::mem::size_of::<Zone>())
        + std::mem::size_of::<SamplePlayer>()) as u64
}

/// Known interpreter machine storage, excluding allocator overhead.
pub fn interpreter_payload_bytes(state: &State) -> Result<u64, Error> {
    if state.descriptor().id == crate::patch_app::ID {
        return state.program_source().map_or(Ok(0), |source| {
            rove_audio::voice_patch::Spec::decode(source)
                .map(|spec| rove_audio::voice_patch::VoicePatch::payload_bytes(&spec))
                .map_err(|_| Error::InvalidProgram)
        });
    }
    state.program_source().map_or(Ok(0), |source| {
        Program::decode(source)
            .map(|program| program.machine_payload_bytes())
            .map_err(|_| Error::InvalidProgram)
    })
}

/// Logical bytes of owned state payload, excluding allocator overhead,
/// spare capacity, package copies and processor allocations.
pub fn state_payload_bytes(state: &State) -> u64 {
    let controls = state.descriptor().controls.len() * std::mem::size_of::<f32>();
    let program = state.program_source().map_or(0, str::len);
    let bank = state.bank_source().map_or(0, str::len);
    (controls + program + bank) as u64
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
    fn empty_account_has_no_reservations() {
        assert_eq!(account(std::iter::empty()), Ok(Reservation::default()));
        assert_eq!(admit(std::iter::empty()), Ok(0));
    }

    #[test]
    fn active_state_payload_is_accounted() {
        let registry = crate::builtins::registry().expect("registry");
        let state = registry.defaults("program_stereo").expect("program");
        let expected = state.descriptor().controls.len() * std::mem::size_of::<f32>()
            + state.program_source().expect("source").len();
        let usage = account([&state, &state]).expect("budget");
        let machine = interpreter_payload_bytes(&state).expect("machine");
        assert!(machine > 0);
        assert_eq!(usage.ram_bytes, 2 * (expected as u64 + machine));
        assert_eq!(usage.gpu_bytes, 0);
    }

    #[test]
    fn fixed_native_buffers_are_accounted() {
        let registry = crate::builtins::registry().expect("registry");
        let delay = registry.defaults("stereo_delay").expect("delay");
        let texture = registry.defaults("texture_effect").expect("texture");
        assert_eq!(native_buffer_bytes(&delay), 768_000);
        assert_eq!(
            native_buffer_bytes(&texture),
            1_536_000 + rove_audio::diffusion::buffer_bytes(48_000)
        );
        let usage = account([&delay, &texture]).expect("budget");
        assert_eq!(
            usage.ram_bytes,
            2_304_000
                + rove_audio::diffusion::buffer_bytes(48_000)
                + state_payload_bytes(&delay)
                + state_payload_bytes(&texture)
        );
    }

    #[test]
    fn reverb_and_spectral_buffers_are_accounted() {
        let registry = crate::builtins::registry().expect("registry");
        let reverb = registry.defaults("stereo_reverb").expect("reverb");
        let spectral = registry.defaults("spectral_effect").expect("spectral");
        assert_eq!(native_buffer_bytes(&reverb), 29_112);
        assert_eq!(native_buffer_bytes(&spectral), 188_560);
    }

    #[test]
    fn physical_model_buffers_are_accounted() {
        let registry = crate::builtins::registry().expect("registry");
        let string = registry.defaults("string_instrument").expect("string");
        let modal = registry.defaults("modal_instrument").expect("modal");
        assert!(native_buffer_bytes(&string) > 750_000);
        assert!(native_buffer_bytes(&modal) > 0);
        let usage = account([&string, &modal]).expect("budget");
        assert_eq!(
            usage.ram_bytes,
            native_buffer_bytes(&string)
                + native_buffer_bytes(&modal)
                + state_payload_bytes(&string)
                + state_payload_bytes(&modal)
        );
    }

    #[test]
    fn sample_bank_reserves_decoded_stereo_capacity() {
        let bytes = sample_bank_reservation_bytes();
        assert!(bytes > 32 * 1024 * 1024);
        assert!(bytes < 33 * 1024 * 1024);
    }

    #[test]
    fn independent_budget_limits() {
        for request in [
            Reservation {
                ram_bytes: rove_core::device::RAM_BYTES + 1,
                ..Reservation::default()
            },
            Reservation {
                ram_bytes: rove_core::device::RAM_BYTES,
                gpu_bytes: rove_core::device::GPU_LAB_BYTES + 1,
                ..Reservation::default()
            },
            Reservation {
                instructions_per_frame: MAX_PROGRAM_INSTRUCTIONS + 1,
                ..Reservation::default()
            },
            Reservation {
                gpu_bytes: 1,
                ..Reservation::default()
            },
        ] {
            let mut used = Reservation::default();
            assert_eq!(used.reserve(request), Err(Error::Budget));
            assert_eq!(used, Reservation::default());
        }
    }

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
