//! Trusted runtime registration of the Plaits VA-derived instrument.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::plaits_va::{Instrument, Model};
use rove_sdk::Processor;

mod descriptors;

pub const ID: &str = "plaits_va";
pub const FM_ID: &str = "plaits_fm";
pub const PD_ID: &str = "plaits_pd";
pub const WS_ID: &str = "plaits_ws";
pub const ADD_ID: &str = "plaits_additive";
pub const GRAIN_ID: &str = "plaits_grain";
pub const WT_ID: &str = "plaits_wavetable";
pub const CHORD_ID: &str = "plaits_chord";
pub const STRINGS_ID: &str = "plaits_string_machine";
pub const CHIP_ID: &str = "plaits_chiptune";
pub const MODAL_ID: &str = "plaits_modal";
pub const PHYSICAL_STRING_ID: &str = "plaits_string";
pub const BASS_DRUM_ID: &str = "plaits_bass_drum";
pub const TERRAIN_ID: &str = "plaits_terrain";
pub const SPEECH_ID: &str = "plaits_speech";
pub const SIX_TEXTURE_ID: &str = "plaits_six_texture";
pub const SIX_KEYS_ID: &str = "plaits_six_keys";
pub const SIX_BASS_ID: &str = "plaits_six_bass";
pub const VCF_ID: &str = "plaits_vcf";
pub const HAT_ID: &str = "plaits_hi_hat";
pub const SNARE_ID: &str = "plaits_snare_drum";
pub const PARTICLE_ID: &str = "plaits_particle";
pub const NOISE_ID: &str = "plaits_noise";
pub const SWARM_ID: &str = "plaits_swarm";

pub(crate) fn model_for_id(id: &str) -> Option<Model> {
    Some(match id {
        ID => Model::Analog,
        FM_ID => Model::FeedbackFm,
        PD_ID => Model::PhaseDistortion,
        WS_ID => Model::Waveshaping,
        ADD_ID => Model::Additive,
        GRAIN_ID => Model::Grain,
        WT_ID => Model::Wavetable,
        CHORD_ID => Model::Chord,
        STRINGS_ID => Model::StringMachine,
        CHIP_ID => Model::Chiptune,
        PARTICLE_ID => Model::Particles,
        NOISE_ID => Model::Noise,
        SWARM_ID => Model::Swarm,
        MODAL_ID => Model::Modal,
        PHYSICAL_STRING_ID => Model::PhysicalString,
        BASS_DRUM_ID => Model::BassDrum,
        TERRAIN_ID => Model::WaveTerrain,
        SPEECH_ID => Model::Speech,
        SIX_TEXTURE_ID => Model::SixOpTexture,
        SIX_KEYS_ID => Model::SixOpKeys,
        SIX_BASS_ID => Model::SixOpBass,
        VCF_ID => Model::AnalogVcf,
        HAT_ID => Model::HiHat,
        SNARE_ID => Model::SnareDrum,
        _ => return None,
    })
}

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut synth = Instrument::with_model(model_for_id(state.descriptor().id)?);
    if let Some(bank) = state.bank_source() {
        let accepted =
            if let Some(kind) = crate::wave_asset::Kind::for_engine(state.descriptor().id) {
                kind.apply(&mut synth, bank).is_some()
            } else if crate::speech_word::supports(state.descriptor().id) {
                crate::speech_word::apply(&mut synth, bank).is_some()
            } else {
                synth.set_fm_bank(&crate::fm_bank::decode(bank)?)
            };
        if !accepted {
            return None;
        }
    }
    for control in state.descriptor().controls {
        if !synth.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(synth))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    for descriptor in descriptors::ALL {
        registry.register(Entry {
            descriptor,
            factory,
        })?;
    }
    Ok(())
}
