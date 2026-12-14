//! Fractional delay using caller-owned, preallocated sample storage.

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
}
