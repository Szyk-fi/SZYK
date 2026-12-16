//! Original ROVE allpass diffusion and spring-inspired dispersive echo.
//! Not a circuit model or a port of a specific commercial spring reverb.

use crate::{delay::DelayCursor, finite_sample};

/// Four serial allpass delay stages. With static coefficients, the
/// cascade has unity magnitude response (apart from rounding).
/// Caller-owned buffers are cleared by construction.
pub struct Diffuser<'a> {
    memory: [&'a mut [f32]; 4],
    cursors: [DelayCursor; 4],
    coefficients: [f32; 4],
}

impl<'a> Diffuser<'a> {
    pub fn new(mut memory: [&'a mut [f32]; 4], coefficients: [f32; 4]) -> Option<Self> {
        if memory
            .iter()
            .any(|line| line.is_empty() || line.len() > 1_000_000)
            || coefficients.iter().any(|v| !(-0.9..=0.9).contains(v))
        {
            return None;
        }
        for line in &mut memory {
            line.fill(0.0);
        }
        Some(Self {
            memory,
            cursors: core::array::from_fn(|_| DelayCursor::default()),
            coefficients,
        })
    }

    pub fn reset(&mut self) {
        for (cursor, line) in self.cursors.iter_mut().zip(&mut self.memory) {
            cursor.reset(line);
        }
    }

    pub fn tick(&mut self, input: f32) -> Option<f32> {
        let mut sample = finite_sample(input).clamp(-1.0, 1.0);
        for ((cursor, line), coefficient) in self
            .cursors
            .iter_mut()
            .zip(&mut self.memory)
            .zip(self.coefficients)
        {
            let delay = line.len();
            sample = cursor.tick_allpass(line, sample, delay, coefficient)?;
        }
        Some(sample)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SpringControl {
    feedback: f64,
    damping: f64,
    dispersion: [f64; 3],
    mix: f64,
}

impl SpringControl {
    /// Feedback and damping are retained fractions. Three first-order
    /// allpass coefficients control frequency-dependent group delay.
    pub fn new(feedback: f32, damping: f32, dispersion: [f32; 3], mix: f32) -> Option<Self> {
        if !(-0.95..=0.95).contains(&feedback)
            || !(0.0..=0.999).contains(&damping)
            || dispersion.iter().any(|v| !(-0.95..=0.95).contains(v))
            || !(0.0..=1.0).contains(&mix)
        {
            return None;
        }
        Some(Self {
            feedback: f64::from(feedback),
            damping: f64::from(damping),
            dispersion: dispersion.map(f64::from),
            mix: f64::from(mix),
        })
    }
}

/// A feedback delay with a lowpass and three dispersive allpass
/// sections inside the loop. Produces spring-like echoes but does
/// not reproduce a measured spring's dispersion or modal density.
/// Static prepared control; parameter changes need a crossfade.
pub struct Spring<'a> {
    memory: &'a mut [f32],
    cursor: DelayCursor,
    low: f64,
    states: [f64; 3],
    control: SpringControl,
}

impl<'a> Spring<'a> {
    pub fn new(memory: &'a mut [f32], control: SpringControl) -> Option<Self> {
        if !(2..=1_000_000).contains(&memory.len()) {
            return None;
        }
        memory.fill(0.0);
        Some(Self {
            memory,
            cursor: DelayCursor::default(),
            low: 0.0,
            states: [0.0; 3],
            control,
        })
    }

    pub fn reset(&mut self) {
        self.cursor.reset(self.memory);
        self.low = 0.0;
        self.states = [0.0; 3];
    }

    pub fn tick(&mut self, input: f32) -> Option<f32> {
        let dry = f64::from(finite_sample(input).clamp(-1.0, 1.0));
        let wet = f64::from(self.cursor.read(self.memory, self.memory.len())?);
        self.low += (1.0 - self.control.damping) * (wet - self.low);
        let mut dispersed = self.low;
        for (state, coefficient) in self.states.iter_mut().zip(self.control.dispersion) {
            let y = *state - coefficient * dispersed;
            *state = dispersed + coefficient * y;
            dispersed = y;
        }
        self.cursor.write_sample(
            self.memory,
            finite_sample((dry + self.control.feedback * dispersed) as f32),
        )?;
        Some(finite_sample(
            ((1.0 - self.control.mix) * dry + self.control.mix * wet) as f32,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{Diffuser, Spring, SpringControl};

    #[test]
    fn diffuser_preserves_impulse_energy() -> Result<(), &'static str> {
        let (mut a, mut b, mut c, mut d) = ([0.0; 7], [0.0; 11], [0.0; 17], [0.0; 23]);
        let mut diffuser = Diffuser::new([&mut a, &mut b, &mut c, &mut d], [0.6, -0.5, 0.7, 0.4])
            .ok_or("diffuser")?;
        let mut energy = 0.0_f64;
        for n in 0..16384 {
            let sample = f64::from(
                diffuser
                    .tick(if n == 0 { 1.0 } else { 0.0 })
                    .ok_or("tick")?,
            );
            energy += sample * sample;
        }
        assert!((energy - 1.0).abs() < 1e-5);
        diffuser.reset();
        assert_eq!(diffuser.tick(0.0), Some(0.0));
        Ok(())
    }

    #[test]
    fn spring_zero_feedback_is_a_causal_echo() -> Result<(), &'static str> {
        let mut memory = [0.0; 16];
        let control = SpringControl::new(0.0, 0.5, [0.6; 3], 1.0).ok_or("control")?;
        let mut spring = Spring::new(&mut memory, control).ok_or("spring")?;
        for n in 0..64 {
            let sample = spring.tick(if n == 0 { 1.0 } else { 0.0 }).ok_or("tick")?;
            assert_eq!(sample, if n == 16 { 1.0 } else { 0.0 });
        }
        Ok(())
    }

    #[test]
    fn dispersive_feedback_decays_and_reset_clears_state() -> Result<(), &'static str> {
        let mut memory = [0.0; 31];
        let control = SpringControl::new(0.9, 0.2, [0.7, -0.8, 0.5], 1.0).ok_or("control")?;
        let mut spring = Spring::new(&mut memory, control).ok_or("spring")?;
        let mut peak = 0.0_f32;
        for n in 0..32768 {
            let sample = spring.tick(if n == 0 { 1.0 } else { 0.0 }).ok_or("tick")?;
            assert!(sample.is_finite());
            if n > 30000 {
                peak = peak.max(sample.abs());
            }
        }
        assert!(peak < 1e-5);
        spring.reset();
        assert_eq!(spring.tick(0.0), Some(0.0));
        assert!(SpringControl::new(1.0, 0.2, [0.7; 3], 1.0).is_none());
        Ok(())
    }
}
