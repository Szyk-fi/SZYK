//! Control-prepared three-band stereo parametric EQ.
//! RBJ peaking sections; frequency design is not part of the audio callback.
use rove_dsp::biquad::{Biquad, Coefficients};
use rove_sdk::{AudioConfig, PrepareError, Processor};

#[derive(Clone, Copy, Debug)]
pub struct Band {
    pub hz: f64,
    pub q: f64,
    pub db: f64,
}

impl Band {
    pub fn coefficients(self, rate: u32) -> Option<Coefficients> {
        if !(8000..=192000).contains(&rate)
            || !(10.0..f64::from(rate) * 0.49).contains(&self.hz)
            || !(0.1..=12.0).contains(&self.q)
            || !(-18.0..=18.0).contains(&self.db)
        {
            return None;
        }
        if self.db == 0.0 {
            return Some(Coefficients::IDENTITY);
        }
        let amplitude = 10.0_f64.powf(self.db / 40.0);
        let omega = core::f64::consts::TAU * self.hz / f64::from(rate);
        let alpha = omega.sin() / (2.0 * self.q);
        let a0 = 1.0 + alpha / amplitude;
        let common = -2.0 * omega.cos() / a0;
        Coefficients::new(
            [
                (1.0 + alpha * amplitude) / a0,
                common,
                (1.0 - alpha * amplitude) / a0,
            ],
            [common, (1.0 - alpha / amplitude) / a0],
        )
    }
}

pub struct StereoEq {
    bands: [Band; 3],
    filters: [[Biquad; 3]; 2],
}

impl StereoEq {
    pub fn new(bands: [Band; 3]) -> Self {
        Self {
            bands,
            filters: core::array::from_fn(|_| {
                core::array::from_fn(|_| Biquad::new(Coefficients::IDENTITY))
            }),
        }
    }
}

impl Processor for StereoEq {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let [a, b, c] = self.bands.map(|band| band.coefficients(config.sample_rate));
        let coefficients = [
            a.ok_or(PrepareError::InvalidConfig)?,
            b.ok_or(PrepareError::InvalidConfig)?,
            c.ok_or(PrepareError::InvalidConfig)?,
        ];
        self.filters =
            core::array::from_fn(|_| coefficients.map(Biquad::new));
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let [filters_l, filters_r] = &mut self.filters;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            for filter in &mut *filters_l {
                *l = filter.tick(*l);
            }
            for filter in &mut *filters_r {
                *r = filter.tick(*r);
            }
        }
    }
}
