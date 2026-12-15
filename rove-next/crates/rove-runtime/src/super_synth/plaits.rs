//! All 24 Plaits-derived slots in a selectable Super Synth layer workspace.
//! The existing fixed legacy workspace and its snapshots remain unchanged.
use super::{Error, PACKAGES};
use crate::{
    app_host::{Hear, Host, Id},
    cartridge_store::Store,
    registry::Registry,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub package: &'static str,
    pub engine: &'static str,
}

const fn slot(package: &'static str, engine: &'static str) -> Slot {
    Slot { package, engine }
}

/// Source slot order. Six-op slots use ROVE starter banks.
pub const SLOTS: [Slot; 24] = [
    slot("rove_analog_vcf", "plaits_vcf"),
    slot("rove_phase_warp", "plaits_pd"),
    slot("rove_fm_bass", "plaits_six_bass"),
    slot("rove_fm_keys", "plaits_six_keys"),
    slot("rove_fm_texture", "plaits_six_texture"),
    slot("rove_wave_terrain", "plaits_terrain"),
    slot("rove_string_machine", "plaits_string_machine"),
    slot("rove_chiptune", "plaits_chiptune"),
    slot("rove_analog", "plaits_va"),
    slot("rove_wavefold", "plaits_ws"),
    slot("rove_feedback_fm", "plaits_fm"),
    slot("rove_grainlets", "plaits_grain"),
    slot("rove_partials", "plaits_additive"),
    slot("rove_wave_atlas", "plaits_wavetable"),
    slot("rove_chord", "plaits_chord"),
    slot("rove_phonemes", "plaits_speech"),
    slot("rove_swarm", "plaits_swarm"),
    slot("rove_clocked_noise", "plaits_noise"),
    slot("rove_particles", "plaits_particle"),
    slot("rove_string_resonator", "plaits_string"),
    slot("rove_resonator", "plaits_modal"),
    slot("rove_bass_drum", "plaits_bass_drum"),
    slot("rove_snare_drum", "plaits_snare_drum"),
    slot("rove_hi_hat", "plaits_hi_hat"),
];

pub const MAX_LAYERS: usize = 3;

/// Build a fresh ordinary host with up to three selected layers, the existing
/// serial effect chain, and explicit performance routing. Duplicate slots
/// intentionally create independent instruments. No running host is mutated.
pub fn build(
    registry: &Registry,
    store: &Store,
    slots: &[usize],
) -> Result<Host, Error> {
    if slots.is_empty() || slots.len() > MAX_LAYERS
        || slots.iter().any(|&index| index >= SLOTS.len())
    {
        return Err(Error::InvalidValue);
    }
    let mut host = Host::new()?;
    for (index, &selected) in slots.iter().enumerate() {
        let entry = SLOTS.get(selected).ok_or(Error::InvalidValue)?;
        let id = host.launch(registry, store, entry.package, 1)?;
        if id != index as Id
            || host.state(id).map(|state| state.descriptor().id) != Some(entry.engine)
        {
            return Err(Error::InvalidWorkspace);
        }
        // Keep individual engine gain bounded when several layers are active.
        host.set(registry, id, "gain", 0.6 / slots.len() as f32)?;
    }
    let first_fx = slots.len() as Id;
    for (index, &(package, release, engine)) in PACKAGES.iter().skip(3).take(3).enumerate() {
        let id = host.launch(registry, store, package, release)?;
        if id != first_fx + index as Id
            || host.state(id).map(|state| state.descriptor().id) != Some(engine)
        {
            return Err(Error::InvalidWorkspace);
        }
    }
    for id in 0..first_fx {
        host.connect_audio(id, first_fx)?;
        host.monitor(id, false, Hear::Processed)?;
    }
    for id in first_fx..first_fx + 2 {
        host.connect_audio(id, id + 1)?;
        host.monitor(id, false, Hear::Processed)?;
        host.set(registry, id, "mix", 0.0)?;
    }
    host.set(registry, first_fx + 1, "gain", 1.0)?;
    host.master(0.7)?;
    host.performance_target(0, true)?;
    host.show(0)?;
    Ok(host)
}
