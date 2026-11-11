//! The supply rail: a reservoir capacitor (a real electrolytic part, so its ESR and capacity wear), a regulator with a
//! finite ripple rejection, and an output impedance that makes the rail sag under load.
use super::part::{Grade, Part, PartKind};
use super::Env;

pub const V_REG: f32 = 15.0;
pub const RAW_DC_V: f32 = 22.7;
pub const R_SRC: f32 = 1.0;
pub const DROPOUT_V: f32 = 2.0;
/// How much of the ripple the regulator still passes while it is out of headroom (its loop has lost most of its gain).
pub const REG_PASS: f32 = 0.1;

#[derive(Clone, Copy, Debug)]
pub struct Supply {
    pub reservoir: Part,
    /// regulator plus distribution impedance, ohms
    pub r_out: f32,
    /// mains frequency, 50 or 60 Hz; the full-wave ripple is twice that
    pub mains_hz: f32,
    /// ripple rejection of the regulator at the ripple frequency, dB
    pub psrr_db: f32,
    /// the unregulated rail with no load, volts, and the transformer and rectifier resistance in front of the reservoir
    pub raw_dc_v: f32,
    pub r_src: f32,
    /// the regulated rail and the headroom the regulator needs above it
    pub v_reg: f32,
    pub dropout_v: f32,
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
        Supply { reservoir: Part::new(PartKind::CapElectro, grade, 2200e-6, serial, id), r_out: 0.25, mains_hz, psrr_db: 60.0, raw_dc_v: RAW_DC_V, r_src: R_SRC, v_reg: V_REG, dropout_v: DROPOUT_V }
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

    /// The same supply under load, with the regulator's headroom: while the valley of the raw ripple stays above the
    /// regulated rail plus its dropout, the regulator rejects the ripple (`psrr_db`) and the rail is steady; when the
    /// valley falls below that (a worn reservoir, a heavy load) the regulator runs out of headroom, the rail sags by the
    /// shortfall and the ripple passes through. Sag is reported as volts below `v_reg`.
    pub fn loaded(&self, env: &Env, rise_k: f32, load_a: f32) -> RailState {
        let cap = self.reservoir.state(env, rise_k, self.v_reg);
        let f = 2.0 * self.mains_hz;
        let i = load_a.max(0.0);
        let raw = i * (1.0 / (f * cap.value.max(1e-9)) + 2.0 * cap.aux[0]);
        let valley = self.raw_dc_v - i * self.r_src - raw;
        let short = (self.v_reg + self.dropout_v - valley).max(0.0);
        let leak = 10f32.powf(-self.psrr_db / 20.0);
        // the part of the ripple cycle spent below the regulator's headroom costs mean rail; the ripple passes only there
        let mean_short = if short <= 0.0 {
            0.0
        } else if short < raw {
            short * short / (2.0 * raw)
        } else {
            short - 0.5 * raw
        };
        RailState { ripple_hz: f, raw_ripple_pp: raw, ripple_pp: raw * leak + REG_PASS * short.min(raw), sag_v: mean_short.min(self.v_reg * 0.5) }
    }
}
