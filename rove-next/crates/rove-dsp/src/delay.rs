//! Fractional delay using caller-owned, preallocated sample storage.
//! Hermite and allpass adapted from stmlib (2014 Emilie Gillet, MIT).
//! See the upstream notice in stmlib.rs.

#[derive(Default)]
pub struct DelayCursor {
    write: usize,
}

impl DelayCursor {
    /// Clear storage outside the real-time path.
    pub fn reset(&mut self, storage: &mut [f32]) {
        storage.fill(0.0);
        self.write = 0;
    }

    /// Read before write, so even a one-sample delay is causal.
    /// Keep the same initialized storage for the lifetime of this cursor.
    /// Delay is in samples; feedback must have magnitude strictly below one.
    /// Invalid arguments do not change state or storage.
    pub fn tick(
        &mut self,
        storage: &mut [f32],
        input: f32,
        delay: f64,
        feedback: f32,
    ) -> Option<f32> {
        let len = storage.len();
        if self.write >= len
            || !(1.0..=len as f64).contains(&delay)
            || !(-1.0..1.0).contains(&feedback)
            || feedback == -1.0
        {
            return None;
        }
        let whole = delay as usize;
        let fraction = delay - whole as f64;
        let index = if self.write >= whole {
            self.write - whole
        } else {
            len - (whole - self.write)
        };
        let older = if index == 0 { len - 1 } else { index - 1 };
        let a = f64::from(crate::finite_sample(*storage.get(index)?));
        let b = f64::from(crate::finite_sample(*storage.get(older)?));
        let wet = crate::finite_sample((a + (b - a) * fraction) as f32);
        *storage.get_mut(self.write)? =
            crate::finite_sample(crate::finite_sample(input) + wet * feedback);
        self.write += 1;
        if self.write == len {
            self.write = 0;
        }
        Some(wet)
    }
    /// Read a causal integer delay, in the same forward-ring convention as tick.
    pub(crate) fn read(&self, storage: &[f32], delay: usize) -> Option<f32> {
        let len = storage.len();
        if self.write >= len || delay == 0 || delay > len {
            return None;
        }
        let index = if self.write >= delay {
            self.write - delay
        } else {
            len - (delay - self.write)
        };
        Some(crate::finite_sample(*storage.get(index)?))
    }

    pub(crate) fn write_sample(&mut self, storage: &mut [f32], sample: f32) -> Option<()> {
        *storage.get_mut(self.write)? = crate::finite_sample(sample);
        self.write += 1;
        if self.write == storage.len() {
            self.write = 0;
        }
        Some(())
    }

    /// Four-point causal fractional delay. Legal delays are 2..=len-2;
    /// all four taps must refer to previously written samples.
    /// Invalid controls leave the cursor and storage unchanged.
    pub fn tick_hermite(
        &mut self,
        storage: &mut [f32],
        input: f32,
        delay: f32,
        feedback: f32,
    ) -> Option<f32> {
        let max_delay = storage.len().checked_sub(2)?;
        if !(2.0..=max_delay as f32).contains(&delay)
            || feedback.abs() >= 1.0
            || !feedback.is_finite()
        {
            return None;
        }
        let whole = delay as usize;
        let fraction = delay - whole as f32;
        let samples = [
            self.read(storage, whole.checked_sub(1)?)?,
            self.read(storage, whole)?,
            self.read(storage, whole.checked_add(1)?)?,
            self.read(storage, whole.checked_add(2)?)?,
        ];
        let wet = crate::stmlib::hermite(samples, fraction)?;
        self.write_sample(storage, crate::finite_sample(input) + wet * feedback)?;
        Some(crate::finite_sample(wet))
    }

    /// Integer-delay allpass using stmlib's sign convention:
    /// w = input + coefficient * delayed; output = delayed - coefficient * w.
    /// Strictly stable coefficient; caller owns and initializes the storage.
    pub fn tick_allpass(
        &mut self,
        storage: &mut [f32],
        input: f32,
        delay: usize,
        coefficient: f32,
    ) -> Option<f32> {
        if !coefficient.is_finite() || coefficient.abs() >= 1.0 {
            return None;
        }
        let delayed = self.read(storage, delay)?;
        let write = crate::finite_sample(crate::finite_sample(input) + coefficient * delayed);
        let output = crate::finite_sample(delayed - coefficient * write);
        self.write_sample(storage, write)?;
        Some(output)
    }
}
