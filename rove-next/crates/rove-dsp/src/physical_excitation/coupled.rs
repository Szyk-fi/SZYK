//! Original ROVE coupled, lumped waveguide excitation models.
//! Fixed round-trip delay and static controls. These are creative
//! instrument cores, not calibrated bowed-string or woodwind solvers.

use crate::{delay::DelayCursor, finite_sample, physical_excitation::bow_force};

/// A single round-trip string with causal friction coupling.
/// The tap is a normalized proxy for string surface velocity.
pub struct BowedString<'a> {
    memory: &'a mut [f32],
    cursor: DelayCursor,
    low: f32,
    feedback: f32,
    damping: f32,
}

impl<'a> BowedString<'a> {
    /// Delay length sets nominal period, with extra phase lag from damping.
    pub fn new(memory: &'a mut [f32], feedback: f32, damping: f32) -> Option<Self> {
        if !(4..=8192).contains(&memory.len())
            || !(0.0..=0.995).contains(&feedback)
            || !(0.0..=0.95).contains(&damping)
        {
            return None;
        }
        memory.fill(0.0);
        Some(Self {
            memory,
            cursor: DelayCursor::default(),
            low: 0.0,
            feedback,
            damping,
        })
    }

    pub fn reset(&mut self) {
        self.cursor.reset(self.memory);
        self.low = 0.0;
    }

    /// Bow speed and pressure are normalized. The friction approximation
    /// feeds the returning wave; bounded saturation prevents runaway.
    /// No separate bridge/nut waves or bow-position interpolation.
    pub fn tick(&mut self, speed: f32, pressure: f32) -> Option<f32> {
        if !(-1.0..=1.0).contains(&speed) || !(0.0..=1.0).contains(&pressure) {
            return None;
        }
        let tap = self.cursor.read(self.memory, self.memory.len())?;
        self.low = finite_sample(self.low + (1.0 - self.damping) * (tap - self.low));
        let relative = speed - tap.clamp(-1.0, 1.0);
        let force = bow_force(relative, pressure)?;
        let next = (self.feedback * self.low + 0.3 * force).clamp(-1.0, 1.0);
        self.cursor.write_sample(self.memory, next)?;
        Some(tap)
    }
}

/// Single-delay, negative-reflection reed pipe with bounded pressure
/// differential and a closing-reed flow curve. A negative reflection
/// places the nominal fundamental at half the round-trip clock rate.
pub struct ReedPipe<'a> {
    memory: &'a mut [f32],
    cursor: DelayCursor,
    low: f32,
    reflection: f32,
    damping: f32,
}

impl<'a> ReedPipe<'a> {
    pub fn new(memory: &'a mut [f32], reflection: f32, damping: f32) -> Option<Self> {
        if !(4..=8192).contains(&memory.len())
            || !(0.0..=0.995).contains(&reflection)
            || !(0.0..=0.95).contains(&damping)
        {
            return None;
        }
        memory.fill(0.0);
        Some(Self {
            memory,
            cursor: DelayCursor::default(),
            low: 0.0,
            reflection,
            damping,
        })
    }

    pub fn reset(&mut self) {
        self.cursor.reset(self.memory);
        self.low = 0.0;
    }

    /// Breath sets mouth pressure, stiffness sets the closure slope.
    /// Excitation is a signed pressure-flow approximation, not a
    /// measured reed characteristic. External breath noise is optional.
    pub fn tick(&mut self, breath: f32, stiffness: f32, noise: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&breath)
            || !(0.5..=4.0).contains(&stiffness)
            || !(-1.0..=1.0).contains(&noise)
        {
            return None;
        }
        let tap = self.cursor.read(self.memory, self.memory.len())?;
        self.low = finite_sample(self.low + (1.0 - self.damping) * (tap - self.low));
        let returning = -self.reflection * self.low;
        let delta = (breath - returning).clamp(-1.0, 1.0);
        let opening = (1.0 - stiffness * delta.abs()).clamp(0.0, 1.0);
        let flow = delta * opening;
        let drive = breath * (0.5 * flow + 0.025 * noise);
        let next = (returning + drive).clamp(-1.0, 1.0);
        self.cursor.write_sample(self.memory, next)?;
        Some(tap)
    }
}

#[cfg(test)]
mod tests {
    use super::{BowedString, ReedPipe};

    #[test]
    fn bowed_excitation_is_causal_and_releases() -> Result<(), &'static str> {
        let mut memory = [0.0; 31];
        let mut bow = BowedString::new(&mut memory, 0.9, 0.1).ok_or("bow")?;
        for _ in 0..31 {
            assert_eq!(bow.tick(0.3, 0.8), Some(0.0));
        }
        assert!(bow.tick(0.3, 0.8).ok_or("sample")?.abs() > 0.01);
        for n in 0..16384 {
            let y = bow.tick(0.0, 0.0).ok_or("release")?;
            assert!(y.is_finite() && y.abs() <= 1.0);
            if n > 16000 {
                assert!(y.abs() < 1e-5);
            }
        }
        bow.reset();
        assert_eq!(bow.tick(0.3, 0.0), Some(0.0));
        Ok(())
    }

    #[test]
    fn pipe_reflects_with_opposite_polarity() -> Result<(), &'static str> {
        let mut memory = [0.0; 8];
        let mut pipe = ReedPipe::new(&mut memory, 0.5, 0.0).ok_or("pipe")?;
        for n in 0..32 {
            let breath = if n == 0 { 0.4 } else { 0.0 };
            let y = pipe.tick(breath, 1.0, 0.0).ok_or("sample")?;
            if n == 8 {
                assert!((y - 0.048).abs() < 1e-6);
            } else if n == 16 {
                assert!((y + 0.024).abs() < 1e-6);
            } else if n % 8 != 0 {
                assert_eq!(y, 0.0);
            }
        }
        pipe.reset();
        assert_eq!(pipe.tick(0.0, 1.0, 0.0), Some(0.0));
        assert!(pipe.tick(1.0, f32::NAN, 0.0).is_none());
        Ok(())
    }
}
