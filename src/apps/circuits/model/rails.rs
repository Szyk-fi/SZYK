//! The supply rail: a reservoir capacitor (a real electrolytic part, so its ESR and capacity wear), a regulator with a
//! finite ripple rejection, and an output impedance that makes the rail sag under load.
use super::part::{Grade, Part, PartKind};
use super::Env;

#[derive(Clone, Copy, Debug)]
pub struct Supply {
    pub reservoir: Part,
    /// regulator plus distribution impedance, ohms
    pub r_out: f32,
    /// mains frequency, 50 or 60 Hz; the full-wave ripple is twice that
    pub mains_hz: f32,
    /// ripple rejection of the regulator at the ripple frequency, dB
    pub psrr_db: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RailState {
    pub ripple_hz: f32,
    /// peak-to-peak ripple on the raw rail, volts
    pub raw_ripple_pp: f32,
    /// peak-to-peak ripple after the regulator, volts
    pub ripple_pp: f32,
    /// how far the regulated rail sits below nominal at this load, volts
    pub sag_v: f32,
}

impl Supply {
    /// A 2200 uF reservoir of the given grade behind a 60 dB regulator and 0.25 ohm of rail impedance.
    pub fn new(grade: Grade, mains_hz: f32, serial: u32, id: u32) -> Supply {
        Supply { reservoir: Part::new(PartKind::CapElectro, grade, 2200e-6, serial, id), r_out: 0.25, mains_hz, psrr_db: 60.0 }
    }

    /// Ripple and sag with `load_a` amps drawn at ambient plus `rise_k`.
    pub fn state(&self, env: &Env, rise_k: f32, load_a: f32) -> RailState {
        let cap = self.reservoir.state(env, rise_k, 15.0);
        let f = 2.0 * self.mains_hz;
        let esr = cap.aux[0];
        // a reservoir discharges I/(f C) between peaks and steps by I * ESR as the current switches
        let raw = load_a.max(0.0) * (1.0 / (f * cap.value.max(1e-9)) + 2.0 * esr);
        RailState { ripple_hz: f, raw_ripple_pp: raw, ripple_pp: raw * 10f32.powf(-self.psrr_db / 20.0), sag_v: load_a.max(0.0) * self.r_out }
    }
}
