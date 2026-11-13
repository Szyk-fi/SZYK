//! The exponential converter: a transistor pair turns a control voltage into an octave, `I = Is * exp(Vbe / Vt)`.
//! It is the first circuit built from parts, and the one where temperature and mismatch are loudest:
//!
//! * `Vt = kT/q` is proportional to temperature, so the scale moves +0.335 % per kelvin (about 4 cents per octave
//!   of control) unless a +3500 ppm/K resistor in the input divider raises the divider ratio at the same rate;
//! * a Vbe offset of the pair shifts the pitch by `dV / (Vt ln 2)`: 1 mV is 67 cents;
//! * a temperature gradient across the pair is a Vbe offset (-2 mV/K).
//!
//! The divider is `r = Rtc / (Rtc + Rs)`; the design value `r0 = Vt(25 C) ln 2 / 1 V` makes one volt exactly one octave
//! at 25 C. The compensation is only as good as the tempco resistor itself (its tolerance and tempco spread).
use super::catalog;
use super::part::{vt, Grade, Part, PartKind, VBE_TEMPCO};
use super::Env;

pub const PART_NAMES: [&str; 4] = ["Q1", "Q2", "TEMPCO R", "SCALE R"];
const RTC_NOMINAL: f32 = 1000.0;

/// Temperature rise above ambient of the two transistors and of the divider resistors, kelvin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rises {
    pub q1: f32,
    pub q2: f32,
    pub res: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ExpConv {
    pub q: [Part; 2],
    pub rtc: Part,
    pub rs: Part,
    /// what SERVICE (trim) cancelled: the offset only, in octaves
    pub trim_oct: f32,
}

impl ExpConv {
    /// A converter for unit `serial`; `path` is the converter's id inside its patch. With `compensated` false the
    /// divider uses a plain metal-film resistor where the tempco resistor goes.
    pub fn new(serial: u32, path: u32, grade: Grade, compensated: bool) -> ExpConv {
        ExpConv::new_at(serial, path, grade, compensated, 25.0)
    }

    /// Like `new`, calibrated at pair (and divider) temperature `t_cal`: one volt is exactly one octave there. A
    /// technician calibrates a warm instrument, so the engine passes ambient 25 C plus the pair's self-heating.
    pub fn new_at(serial: u32, path: u32, grade: Grade, compensated: bool, t_cal: f32) -> ExpConv {
        let r0 = vt(t_cal) * std::f32::consts::LN_2;
        let rtc_kind = if compensated { PartKind::ResistorTempco } else { PartKind::ResistorMetal };
        // the divider is set with the parts' own nominal tempcos in force, so a perfect unit is exact at `t_cal`
        let heat = |k: PartKind| 1.0 + catalog::spec(k, grade, 1.0).tempco_ppm * 1e-6 * (t_cal - 25.0);
        let rtc_at_cal = RTC_NOMINAL * heat(rtc_kind);
        let rs_nominal = rtc_at_cal * (1.0 / r0 - 1.0) / heat(PartKind::ResistorMetal);
        ExpConv {
            q: [Part::new(PartKind::Bjt, grade, 1e-14, serial, path ^ 0x51), Part::new(PartKind::Bjt, grade, 1e-14, serial, path ^ 0x52)],
            rtc: Part::new(rtc_kind, grade, RTC_NOMINAL, serial, path ^ 0x53),
            rs: Part::new(PartKind::ResistorMetal, grade, rs_nominal, serial, path ^ 0x54),
            trim_oct: 0.0,
        }
    }

    /// The divider ratio now.
    pub fn divider(&self, env: &Env, rise: &Rises) -> f32 {
        let (a, b) = (self.rtc.state(env, rise.res, 0.0).value, self.rs.state(env, rise.res, 0.0).value);
        a / (a + b)
    }

    /// Octaves of pitch produced by `cv_oct` volts at the control input (one volt per octave is the design).
    pub fn octaves(&self, cv_oct: f32, env: &Env, rise: &Rises) -> f32 {
        let (sa, sb) = (self.q[0].state(env, rise.q1, 0.0), self.q[1].state(env, rise.q2, 0.0));
        let (ta, tb) = (env.t_amb + rise.q1, env.t_amb + rise.q2);
        let vt_mean = vt(0.5 * (ta + tb));
        let per_oct = vt_mean * std::f32::consts::LN_2;
        let scale = cv_oct * self.divider(env, rise) / per_oct;
        let vos = (sa.aux[0] - sb.aux[0]) + VBE_TEMPCO * (ta - tb);
        scale + vos / per_oct + self.trim_oct
    }

    /// Pitch error in cents at `cv_oct`.
    pub fn error_cents(&self, cv_oct: f32, env: &Env, rise: &Rises) -> f32 {
        1200.0 * (self.octaves(cv_oct, env, rise) - cv_oct)
    }

    /// SERVICE: cancel the offset (the error at zero control voltage). Scale, tempco and noise are not touched.
    pub fn trim(&mut self, env: &Env, rise: &Rises) {
        self.trim_oct = 0.0;
        self.trim_oct = -self.octaves(0.0, env, rise);
    }

    /// Which part made the error: for each part, the cents the unit loses if only that part is made perfect and new.
    pub fn contributions(&self, cv_oct: f32, env: &Env, rise: &Rises) -> [(&'static str, f32); 4] {
        let total = self.error_cents(cv_oct, env, rise);
        let mut out = [("", 0.0f32); 4];
        for (i, slot) in out.iter_mut().enumerate() {
            let mut c = *self;
            match i {
                0 => c.q[0] = self.q[0].ideal(),
                1 => c.q[1] = self.q[1].ideal(),
                2 => c.rtc = self.rtc.ideal(),
                _ => c.rs = self.rs.ideal(),
            }
            *slot = (PART_NAMES[i], total - c.error_cents(cv_oct, env, rise));
        }
        out
    }
}
