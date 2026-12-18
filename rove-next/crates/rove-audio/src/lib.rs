//! Bounded stereo processing chain and prepared sample-domain graph.
pub mod analysis;
pub mod braids_instrument;
pub mod capture;
pub mod chord_motion;
pub mod classic_tide;
pub mod clock_lens;
pub mod compressor;
pub mod control_adapter;
pub mod control_flux;
pub mod cross_mod;
pub mod diffusion;
pub mod digital_texture;
pub mod dj;
pub mod dual_lfo;
pub mod effect_adapter;
pub mod elements_instrument;
pub mod eq;
pub mod exchange;
pub mod fft;
pub mod fm_instrument;
pub mod foundry;
pub mod frame_morph;
pub mod grain_effect;
pub mod granular;
pub mod graph;
pub mod hold_lab;
pub mod instrument_adapter;
pub mod ladder_effect;
pub mod legacy_adsr;
pub mod live_granular;
pub mod looper;
pub mod modal_instrument;
pub mod morph;
pub mod morph_effect;
pub mod noise_percussion;
pub mod output;
pub mod oversample;
pub mod phase_instrument;
pub mod plaits_va;
pub mod program;
pub mod quad_ramp;
pub mod random_motion;
pub mod reference_render;
pub mod reference_synth;
pub mod resample;
pub mod reverb;
pub mod rings_instrument;
pub mod sample;
pub mod sample_player;
pub mod scratch;
pub mod segment_envelope;
pub mod signal_graph;
pub mod spectral_effect;
pub mod spectrum;
pub mod stereo_delay;
pub mod stft;
pub mod string_instrument;
pub mod telemetry;
pub mod texture;
pub mod texture_effect;
pub mod voice_patch;
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub struct Chain {
    config: AudioConfig,
    nodes: Vec<Box<dyn Processor>>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum BlockError {
    LengthMismatch,
    TooLarge,
    NonFinite,
    InvalidEvents,
    ModulationRejected,
}

impl Chain {
    pub fn new(
        config: AudioConfig,
        mut nodes: Vec<Box<dyn Processor>>,
    ) -> Result<Self, PrepareError> {
        if config.sample_rate == 0 || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        for node in &mut nodes {
            node.prepare(config)?;
        }
        Ok(Self { config, nodes })
    }
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) -> Result<(), BlockError> {
        if left.len() != right.len() {
            left.fill(0.0);
            right.fill(0.0);
            return Err(BlockError::LengthMismatch);
        }
        if left.len() > self.config.max_frames {
            left.fill(0.0);
            right.fill(0.0);
            return Err(BlockError::TooLarge);
        }
        if left.iter().chain(right.iter()).any(|x| !x.is_finite()) {
            left.fill(0.0);
            right.fill(0.0);
            return Err(BlockError::NonFinite);
        }
        for node in &mut self.nodes {
            node.process(left, right);
            if left.iter().chain(right.iter()).any(|x| !x.is_finite()) {
                left.fill(0.0);
                right.fill(0.0);
                return Err(BlockError::NonFinite);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Gain(f32);
    impl Processor for Gain {
        fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
            Ok(())
        }
        fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
            for x in l.iter_mut().chain(r.iter_mut()) {
                *x *= self.0;
            }
        }
    }
    #[test]
    fn ordered_processing_and_invalid_block_silence() {
        let mut c = Chain::new(
            rove_sdk::TARGET,
            vec![Box::new(Gain(0.5)), Box::new(Gain(0.5))],
        )
        .expect("prepare");
        let (mut l, mut r) = ([1.0; 128], [-1.0; 128]);
        assert_eq!(c.process(&mut l, &mut r), Ok(()));
        assert_eq!(l, [0.25; 128]);
        assert_eq!(r, [-0.25; 128]);
        l[0] = f32::NAN;
        assert_eq!(c.process(&mut l, &mut r), Err(BlockError::NonFinite));
        assert_eq!(l, [0.0; 128]);
        assert_eq!(r, [0.0; 128]);
    }
}
