//! Per-voice loudness trim: every (family, voice) is measured at full accent and trimmed so that any ring, whatever it
//! plays, sits within about 1.5 dB of the others. The table is written by `ORRERY_WRITE_GAINS=1 cargo test gains_measure`.

use super::model::N_FAMS;

/// The trim for voice `voice` of family `fam` (1.0 when unknown).
pub fn voice_gain(fam: u8, voice: u8) -> f32 {
    #[cfg(test)]
    if let Some(t) = OVERRIDE.with(|c| c.get()) {
        return t.get(fam as usize).and_then(|f| f.get(voice as usize)).copied().unwrap_or(1.0);
    }
    TABLE.get(fam as usize).and_then(|f| f.get(voice as usize)).copied().unwrap_or(1.0)
}

/// Tests measure with their own table (all ones, then the one they derive) on their own thread.
#[cfg(test)]
thread_local! {
    pub static OVERRIDE: std::cell::Cell<Option<&'static [[f32; 16]; N_FAMS]>> = const { std::cell::Cell::new(None) };
}

pub const TABLE: [[f32; 16]; N_FAMS] = [
    [1.321, 2.181, 2.648, 1.698, 2.053, 1.307, 1.402, 1.407, 1.522, 1.103, 1.436, 1.451, 1.000, 1.000, 1.000, 1.000],
    [0.568, 0.863, 0.610, 0.672, 1.009, 3.999, 3.598, 9.949, 5.328, 5.961, 1.653, 3.263, 2.502, 2.074, 0.598, 2.325],
    [0.509, 0.800, 0.622, 0.640, 0.674, 5.894, 1.344, 15.099, 8.421, 6.785, 8.633, 3.656, 7.209, 3.806, 0.758, 2.753],
    [0.529, 0.906, 0.537, 0.544, 0.564, 3.359, 2.971, 20.800, 9.277, 7.176, 14.714, 3.751, 3.514, 3.208, 0.573, 2.651],
    [0.497, 0.768, 0.515, 0.537, 0.579, 3.758, 2.460, 20.800, 10.849, 7.810, 9.329, 5.181, 5.322, 3.400, 0.621, 2.785],
    [0.504, 0.681, 0.522, 0.534, 0.549, 2.680, 2.357, 8.054, 11.295, 3.809, 10.228, 4.531, 10.345, 2.032, 0.597, 2.774],
    [0.542, 0.949, 0.661, 0.758, 1.282, 5.764, 3.158, 13.410, 7.196, 6.388, 1.655, 3.833, 2.315, 2.492, 0.628, 2.550],
    [4.091, 2.667, 2.269, 1.486, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000],
    [3.472, 2.089, 11.369, 9.232, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000],
    [4.001, 4.298, 4.050, 2.479, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000],
    [1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000],
];
