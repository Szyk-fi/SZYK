//! Control-range waveshaping layer derived from pinned Tides 2
//! ramp_shaper.h and poly_slope_generator.h. The resource module retains
//! the original MIT notices. This does not implement audio-range BLEP/BLAMP.
use super::{luts, Mode};

#[derive(Clone, Copy, Debug, Default)]
pub struct Shaper {
    previous_input: f32,
    previous_output: f32,
    breakpoint: f32,
    lowpass: [f32; 2],
}

impl Shaper {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Input is the upstream skewed phase (not a voltage). Loop output is
    /// normalized bipolar CV; one-shot and gate modes are unipolar.
    pub fn tick(
        &mut self,
        mode: Mode,
        phase: f32,
        shape: f32,
        smoothness: f32,
        frequency: f32,
    ) -> Option<f32> {
        if !(0.0..=1.0).contains(&phase)
            || !(0.0..=1.0).contains(&shape)
            || !(0.0..=1.0).contains(&smoothness)
            || !(0.0..=0.25).contains(&frequency)
        {
            return None;
        }
        let row = shape * 5.9999 + 5.0;
        let mut value = luts::shape(phase, row)?;
        if mode == Mode::AttackRelease {
            let rising = self.previous_input <= 0.5 && phase > 0.5;
            let falling = self.previous_input > 0.5 && phase < 0.5;
            if rising || falling {
                self.breakpoint = self.previous_output;
            } else if phase == 1.0 {
                self.breakpoint = 1.0;
            } else if phase == 0.5 {
                self.breakpoint = 0.0;
            }
            value = if phase <= 0.5 {
                self.breakpoint + (1.0 - self.breakpoint) * value
            } else {
                self.breakpoint * value
            };
        }
        self.previous_input = phase;
        self.previous_output = value;
        let amount = (2.0 * (smoothness - 0.5)).max(0.0);
        let mut output = luts::fold(value.clamp(0.0, 1.0), amount, mode == Mode::Loop)?;
        if smoothness < 0.5 {
            let ratio = smoothness * 2.0;
            let ratio = ratio * ratio;
            let ratio = ratio * ratio;
            let base = frequency * 0.5;
            let coefficient = base + (1.0 - base) * ratio;
            let [first, second] = &mut self.lowpass;
            *first += coefficient * (output - *first);
            *second += coefficient * (*first - *second);
            output = *second;
        }
        Some(output.clamp(-1.0, 1.0))
    }
}
