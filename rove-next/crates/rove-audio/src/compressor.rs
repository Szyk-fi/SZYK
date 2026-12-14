//! Static compressor settings prepared outside the real-time path.
use rove_dsp::dynamics::{Compressor, GainCurve, CURVE_PEAK, CURVE_POINTS};
use rove_sdk::{AudioConfig, PrepareError, Processor};

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
}

impl Settings {
    fn prepare(self, rate: u32) -> Option<Compressor> {
        if !(8000..=192000).contains(&rate)
            || !(-24.0..=0.0).contains(&self.threshold_db)
            || !(1.0..=20.0).contains(&self.ratio)
            || !(0.1..=200.0).contains(&self.attack_ms)
            || !(1.0..=2000.0).contains(&self.release_ms)
        {
            return None;
        }
        let threshold = 10.0_f64.powf(f64::from(self.threshold_db) / 20.0);
        let exponent = 1.0 / f64::from(self.ratio) - 1.0;
        let curve = GainCurve::new(core::array::from_fn(|i| {
            let peak = f64::from(CURVE_PEAK) * i as f64 / (CURVE_POINTS - 1) as f64;
            if peak <= threshold {
                1.0
            } else {
                (peak / threshold).powf(exponent) as f32
            }
        }))?;
        let coefficient = |ms: f32| {
            (1.0 - (-1000.0 / (f64::from(rate) * f64::from(ms))).exp()) as f32
        };
        Compressor::new(
            curve,
            coefficient(self.attack_ms),
            coefficient(self.release_ms),
        )
    }
}

pub struct StereoCompressor {
    settings: Settings,
    engine: Option<Compressor>,
}

impl StereoCompressor {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            engine: None,
        }
    }

    pub fn gain(&self) -> Option<f32> {
        self.engine.as_ref().map(Compressor::gain)
    }
}

impl Processor for StereoCompressor {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.engine = Some(
            self.settings
                .prepare(config.sample_rate)
                .ok_or(PrepareError::InvalidConfig)?,
        );
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(engine) = self.engine.as_mut() else {
            left.fill(0.0);
            right.fill(0.0);
            return;
        };
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            [*l, *r] = engine.tick(*l, *r);
        }
    }
}
