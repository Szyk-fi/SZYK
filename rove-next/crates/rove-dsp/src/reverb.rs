//! Four-line feedback delay network using an orthonormal Hadamard matrix.

pub struct Fdn {
    positions: [usize; 4],
    low: [f32; 4],
    gains: [f32; 4],
    damping: f32,
}

impl Fdn {
    /// Each gain is below unity. Damping is the retained low-pass state.
    pub fn new(gains: [f32; 4], damping: f32) -> Option<Self> {
        if !gains.iter().all(|v| (0.0..1.0).contains(v))
            || !(0.0..1.0).contains(&damping)
        {
            return None;
        }
        Some(Self {
            positions: [0; 4],
            low: [0.0; 4],
            gains,
            damping,
        })
    }

    /// The caller retains four initialized, nonempty delay buffers.
    /// Invalid storage is rejected before changing the network state.
    pub fn tick(
        &mut self,
        memory: &mut [&mut [f32]; 4],
        input: [f32; 2],
    ) -> Option<[f32; 2]> {
        let mut delayed = [0.0; 4];
        for ((value, line), &position) in delayed.iter_mut().zip(memory.iter()).zip(&self.positions)
        {
            *value = crate::finite_sample(*line.get(position)?);
        }
        for (low, &value) in self.low.iter_mut().zip(&delayed) {
            *low = crate::finite_sample(*low * self.damping + value * (1.0 - self.damping));
        }
        let mixed = hadamard(self.low);
        let [l, r] = input.map(crate::finite_sample);
        let injection = [
            (l + r) * 0.5,
            (l - r) * 0.5,
            (-l + r) * 0.5,
            (-l - r) * 0.5,
        ];
        for ((((line, position), &gain), &feedback), &dry) in memory
            .iter_mut()
            .zip(&mut self.positions)
            .zip(&self.gains)
            .zip(&mixed)
            .zip(&injection)
        {
            *line.get_mut(*position)? = crate::finite_sample(dry + feedback * gain);
            *position += 1;
            if *position == line.len() {
                *position = 0;
            }
        }
        let [a, b, c, d] = delayed;
        Some([
            crate::finite_sample((a + b - c - d) * 0.5),
            crate::finite_sample((a - b + c - d) * 0.5),
        ])
    }
}

fn hadamard([a, b, c, d]: [f32; 4]) -> [f32; 4] {
    [
        (a + b + c + d) * 0.5,
        (a - b + c - d) * 0.5,
        (a + b - c - d) * 0.5,
        (a - b - c + d) * 0.5,
    ]
}
