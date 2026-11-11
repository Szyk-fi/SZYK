//! `Part`, `PartState` and the one rule that turns a part into its effective values:
//!
//! ```text
//! x_eff = nominal * (1 + tol * draw) * (1 + tempco * (T - 25)) * (1 + age_drift(kind, wear)) * bias_curve(kind, v_dc)
//! ```
//!
//! A part is plain `Copy` data with no buffers; `state` is pure and allocation free, so a block can call it at control
//! rate for every part it owns.
use super::catalog::{age_weight, spec as catalog_spec, PartSpec};
use super::rng;
use super::Env;

#[allow(dead_code)] // kept for the block library and the bench (later milestones)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    ResistorCarbon,
    ResistorMetal,
    ResistorTempco,
    Pot,
    CapFilm,
    CapCeramic,
    CapElectro,
    Diode,
    Bjt,
    OpAmp,
    Ota,
    Jfet,
}

/// The tolerance and tempco bin a part was bought in.
#[allow(dead_code)] // kept for the block library and the bench (later milestones)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Premium = 0,
    Standard = 1,
    Cheap = 2,
    Vintage = 3,
}

/// Per-part wear: follow the global AGE (weighted by the kind), or a value of its own that overrides it either way
/// (`Local(0.0)` is a replaced part in an old instrument).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wear {
    Inherit,
    Local(f32),
}

pub const BOLTZMANN: f32 = 1.380_649e-23;
pub const CHARGE: f32 = 1.602_176_6e-19;
/// Base-emitter voltage temperature coefficient at constant current, volts per kelvin.
pub const VBE_TEMPCO: f32 = -2.0e-3;
const T_REF_C: f32 = 25.0;

pub fn kelvin(c: f32) -> f32 {
    c + 273.15
}
/// Thermal voltage kT/q in volts at `c` degrees Celsius (25.85 mV at 300 K).
pub fn vt(c: f32) -> f32 {
    BOLTZMANN * kelvin(c) / CHARGE
}

/// What a block reads, derived at control rate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PartState {
    /// effective R (ohm), C (farad), Vf (volt), Is (amp), GBW (Hz) or gm scale, after tolerance, temperature, wear
    pub value: f32,
    /// kind specific, see `Part::state`
    pub aux: [f32; 3],
    /// voltage noise density in V per root Hz (resistors); 0 for the kinds that are not modelled as noisy
    pub noise_density: f32,
}

impl PartState {
    /// RMS noise over a bandwidth in hertz.
    #[allow(dead_code)]
    pub fn noise_rms(&self, bandwidth_hz: f32) -> f32 {
        self.noise_density * bandwidth_hz.max(0.0).sqrt()
    }
}

/// One physical part of one unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub spec: PartSpec,
    /// the stable id of this part inside its patch (`rng::path_id`)
    pub id: u32,
    /// frozen tolerance draw, -1..1
    pub draw: f32,
    /// second independent draw (tempco spread, drift direction, beta)
    pub draw2: f32,
    pub wear: Wear,
}

impl Part {
    /// A new part of the unit `serial`; the same (serial, id) always gives the same part.
    pub fn new(kind: PartKind, grade: Grade, nominal: f32, serial: u32, id: u32) -> Part {
        Part::from_spec(catalog_spec(kind, grade, nominal), serial, id)
    }
    pub fn from_spec(spec: PartSpec, serial: u32, id: u32) -> Part {
        Part { spec, id, draw: rng::binned(rng::hash(serial, id, 0)), draw2: rng::binned(rng::hash(serial, id, 1)), wear: Wear::Inherit }
    }
    /// The same part as a perfect, new, nominal one (used to ask how much of an error this part is responsible for).
    pub fn ideal(&self) -> Part {
        Part { draw: 0.0, draw2: 0.0, wear: Wear::Local(0.0), spec: PartSpec { tc_spread: 0.0, ..self.spec }, ..*self }
    }
    #[allow(dead_code)]
    /// REDRAW: a new tolerance draw of the same grade.
    pub fn redraw(&mut self, serial: u32, generation: u32) {
        self.draw = rng::binned(rng::hash(serial, self.id, 0x100 + generation * 2));
        self.draw2 = rng::binned(rng::hash(serial, self.id, 0x101 + generation * 2));
    }
    /// REPLACE: new from the bin, wear 0 (the tolerance draw is kept: a replacement is another part from the same bin,
    /// callers who want a fresh draw call `redraw` too).
    pub fn replace(&mut self) {
        self.wear = Wear::Local(0.0);
    }

    /// Wear 0..1 in force given the global AGE.
    pub fn wear_eff(&self, age: f32) -> f32 {
        match self.wear {
            Wear::Inherit => (age.clamp(0.0, 1.0) * age_weight(self.spec.kind)).clamp(0.0, 1.0),
            Wear::Local(w) => w.clamp(0.0, 1.0),
        }
    }

    /// The effective values at part temperature `ambient + rise_k` with `v_dc` volts across or through it.
    pub fn state(&self, env: &Env, rise_k: f32, v_dc: f32) -> PartState {
        use PartKind::*;
        let sp = &self.spec;
        let t = env.t_amb + rise_k;
        let chaos = env.chaos.clamp(0.0, 1.0);
        let (d, d2) = (self.draw * chaos, self.draw2 * chaos);
        let w = self.wear_eff(env.age);
        let sign2 = if self.draw2 >= 0.0 { 1.0 } else { -1.0 };
        let bin = if d > 0.0 && sp.tol_up > 0.0 { sp.tol_up } else { sp.tol };
        let tol_f = 1.0 + bin * d;
        let tc = sp.tempco_ppm * (1.0 + sp.tc_spread * d2);
        let temp_f = 1.0 + tc * 1e-6 * (t - T_REF_C);
        let base = sp.nominal * tol_f * temp_f;
        let mut st = PartState::default();
        match sp.kind {
            ResistorCarbon | ResistorMetal | ResistorTempco => {
                let drift = match sp.kind {
                    ResistorCarbon => 0.08 * w,
                    ResistorMetal | ResistorTempco => 0.005 * w,
                    _ => 0.0,
                };
                st.value = base * (1.0 + drift);
                // carbon grows noisier with wear (6 dB at the end of life); excess noise only where DC flows
                let gain = if sp.kind == ResistorCarbon { 1.0 + w } else { 1.0 };
                st.aux[0] = gain;
                st.noise_density = (4.0 * BOLTZMANN * kelvin(t) * st.value.max(0.0)).sqrt() * gain;
            }
            Pot => {
                st.value = base * (1.0 + 0.02 * w);
                st.aux = [0.05 + 10.0 * w * w, 0.02 + 0.10 * w, 5.0 + 50.0 * w]; // wiper events per second, taper error, end resistance
            }
            CapFilm => {
                st.value = base * (1.0 - 0.01 * w);
                st.aux = [0.05, 0.0, 0.0005 * (1.0 + w)]; // ESR, unused, dielectric absorption
            }
            CapCeramic => {
                // X7R loses up to 35 % at its rated bias (50 V) and a further 10 % over its life
                let bias = 1.0 - 0.35 * (v_dc.abs() / 50.0).min(1.0);
                st.value = base * (1.0 - 0.10 * w) * bias;
                st.aux = [0.05, 0.02, 0.02]; // ESR, cubic voltage coefficient (adds third harmonic), DA
            }
            CapElectro => {
                let cold = (1.0 + 0.02 * (T_REF_C - t)).max(0.5);
                let c0 = sp.nominal.max(1e-12);
                let esr0 = 0.15 / (std::f32::consts::TAU * 120.0 * c0); // tan(delta) 0.15 at 120 Hz
                st.value = base * (1.0 - 0.30 * w);
                // leakage 0.01 * C * V amps new, up to 6x at the end of life, doubling every 20 K
                st.aux = [esr0 * (1.0 + 3.0 * w) * cold, 0.01 * st.value * v_dc.abs() * (1.0 + 5.0 * w) * 2f32.powf((t - T_REF_C) / 20.0), 0.10];
            }
            Diode => {
                // no two diodes age alike: the shift is 30 mV at the end of life, half as much again either way
                st.aux[1] = 0.030 * w * (1.0 + 0.5 * d2); // Vf shift from wear
                st.value = base + st.aux[1];
                st.aux[0] = 1e-9 * (1.0 + 9.0 * w) * 2f32.powf((t - T_REF_C) / 10.0); // leakage
            }
            Bjt => {
                // Is doubles about every 5 K
                st.value = sp.nominal * (1.0 + sp.tol * d) * 2f32.powf((t - T_REF_C) / 5.0) * (1.0 + 0.05 * w * sign2);
                // each device carries sigma/sqrt(2) of the pair's offset
                let dev = sp.offset_sigma * std::f32::consts::FRAC_1_SQRT_2 * 2.0 * d;
                let aged = 0.5e-3 * w * sign2;
                // beta: 2:1 spread in a batch, +0.5 %/K, a little drift
                let beta = 100.0 * 2f32.powf(d2) * (1.0 + 0.005 * (t - T_REF_C)) * (1.0 - 0.05 * w);
                st.aux = [dev + aged, beta, 30.0 * (1.0 + 0.2 * d)];
            }
            OpAmp => {
                st.value = base * (1.0 - 0.10 * w);
                st.aux = [sp.offset_sigma * 2.0 * d + 0.003 * w * sign2, 50e-9 * (1.0 + 4.0 * w), 0.5]; // offset V, bias A, slew V/us
            }
            Jfet => {
                // Idss: loose from part to part, a third of a percent less per kelvin, a little less with age;
                // the pinch-off voltage is the part's own too
                st.value = base * (1.0 - 0.003 * (t - T_REF_C)) * (1.0 - 0.05 * w);
                st.aux = [-2.0 * (1.0 + 0.15 * d2), 0.0, 0.0];
            }
            Ota => {
                st.value = base * (1.0 - 0.05 * w);
                st.aux = [sp.offset_sigma * 2.0 * d + 0.003 * w * sign2, 20e-9 * (1.0 + 4.0 * w), 0.0];
            }
        }
        st
    }
}

/// Electrolytic life rate: the 10 degree rule, 1.0 at 85 C core temperature, doubling for every 10 K hotter.
pub fn electrolytic_life_rate(core_c: f32) -> f32 {
    2f32.powf((core_c - 85.0) / 10.0)
}

/// Pitch error in cents of an exponential converter for `dv` volts of Vbe offset at `c` degrees Celsius.
pub fn vbe_offset_cents(dv: f32, c: f32) -> f32 {
    1200.0 * dv / (vt(c) * std::f32::consts::LN_2)
}

/// The backlash of a pot as a fraction of its travel: the shaft turns this far before the wiper follows. A new pot
/// has a fifth of a percent, a worn-out one two percent more.
pub fn pot_backlash(wear: f32) -> f32 {
    0.002 + 0.02 * wear.clamp(0.0, 1.0)
}

/// Where a pot's wiper really is. It follows the shaft with backlash: turning back by less than the slack moves
/// nothing, so the same knob position gives two values depending on which way it was reached (hysteresis). The
/// state lives on the part that has it, never globally.
#[derive(Clone, Copy, Debug)]
pub struct Wiper {
    pos: f32,
}
impl Default for Wiper {
    fn default() -> Self {
        Wiper::new()
    }
}
impl Wiper {
    pub const fn new() -> Wiper {
        Wiper { pos: f32::NAN }
    }
    /// The wiper position for shaft position `knob` with `slack` of backlash (the first call puts it on the shaft).
    pub fn follow(&mut self, knob: f32, slack: f32) -> f32 {
        self.pos = if self.pos.is_nan() { knob } else { self.pos.clamp(knob - slack, knob + slack) };
        self.pos
    }
}
