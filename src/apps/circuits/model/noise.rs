//! Noise as parts make it. There is no master hiss: a stage's noise is what its own parts produce (a resistor's
//! thermal noise from `PartState::noise_density`, more from a worn carbon part), multiplied by the gain that follows
//! them and by the root of the bandwidth the stage passes. A block owns one `Hiss` per noisy stage.

/// The audio bandwidth a stage's noise is taken over, hertz.
pub const AUDIO_BW_HZ: f32 = 20_000.0;

/// A small seeded generator of unit-variance noise (four uniform draws: close enough to Gaussian). No allocation, no
/// global state; a block seeds it from its unit and its place in the patch, so a unit's noise is repeatable.
#[derive(Clone, Copy, Debug)]
pub struct Hiss(u32);
impl Hiss {
    pub fn new(seed: u32) -> Hiss {
        Hiss(seed.wrapping_mul(0x9E37_79B9) | 1)
    }
    /// Uniform in -1..1.
    #[inline]
    pub fn uni(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 8_388_608.0 - 1.0
    }
    /// Zero mean, unit variance.
    #[inline]
    pub fn gauss(&mut self) -> f32 {
        (self.uni() + self.uni() + self.uni() + self.uni()) * 0.866_025_4
    }
}

/// The rms voltage a stage puts out from sources of the given densities (volts per root hertz, uncorrelated, so
/// their powers add), over `bandwidth_hz`, after `gain`.
pub fn stage_noise_v(densities: &[f32], bandwidth_hz: f32, gain: f32) -> f32 {
    densities.iter().map(|d| d * d).sum::<f32>().sqrt() * bandwidth_hz.max(0.0).sqrt() * gain
}
