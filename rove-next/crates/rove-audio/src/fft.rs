//! Prepared radix-2 complex transforms. Construct off the audio callback.
//! Execution reuses caller storage. Callback deadline compliance is not measured.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    fn multiply(self, rhs: Self) -> Self {
        Self {
            re: self.re * rhs.re - self.im * rhs.im,
            im: self.re * rhs.im + self.im * rhs.re,
        }
    }
}

pub struct FftPlan {
    size: usize,
    twiddles: Vec<Complex>,
}

impl FftPlan {
    pub fn new(size: usize) -> Option<Self> {
        if !(64..=8192).contains(&size) || !size.is_power_of_two() {
            return None;
        }
        let twiddles = (0..size / 2)
            .map(|i| {
                let phase = -core::f64::consts::TAU * i as f64 / size as f64;
                Complex {
                    re: phase.cos(),
                    im: phase.sin(),
                }
            })
            .collect();
        Some(Self { size, twiddles })
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// Unnormalized forward transform with negative exponential sign.
    pub fn forward(&self, work: &mut [Complex]) -> bool {
        self.transform(work, false)
    }

    /// Inverse transform with 1/N normalization.
    pub fn inverse(&self, work: &mut [Complex]) -> bool {
        self.transform(work, true)
    }

    fn transform(&self, work: &mut [Complex], inverse: bool) -> bool {
        let n = self.size;
        if work.len() != n {
            return false;
        }
        let shift = usize::BITS - n.trailing_zeros();
        for i in 0..n {
            let reversed = i.reverse_bits() >> shift;
            if i < reversed {
                work.swap(i, reversed);
            }
        }
        let mut width = 2;
        while width <= n {
            let half = width / 2;
            let stride = n / width;
            for chunk in work.chunks_exact_mut(width) {
                let (left, right) = chunk.split_at_mut(half);
                for (i, (a, b)) in left.iter_mut().zip(right).enumerate() {
                    let mut twiddle = self.twiddles[i * stride];
                    if inverse {
                        twiddle.im = -twiddle.im;
                    }
                    let t = b.multiply(twiddle);
                    let u = *a;
                    *a = Complex {
                        re: u.re + t.re,
                        im: u.im + t.im,
                    };
                    *b = Complex {
                        re: u.re - t.re,
                        im: u.im - t.im,
                    };
                }
            }
            width *= 2;
        }
        if inverse {
            let normalization = 1.0 / n as f64;
            for bin in work {
                bin.re *= normalization;
                bin.im *= normalization;
            }
        }
        true
    }
}
