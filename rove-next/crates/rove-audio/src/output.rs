//! Explicit output processor. Place last, before a physical or offline sink.
use rove_dsp::output::{OutputGuard, ProtectionStats};
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub struct OutputProtection(OutputGuard);

impl OutputProtection {
    pub fn new(ceiling: f32) -> Option<Self> {
        OutputGuard::new(ceiling).map(Self)
    }

    pub fn stats(&self) -> ProtectionStats {
        self.0.stats()
    }
}

impl Processor for OutputProtection {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if config.sample_rate == 0 || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.0.reset_stats();
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            (*l, *r) = self.0.tick(*l, *r);
        }
    }
}
