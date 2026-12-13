//! Trusted processor interface. Preparation is outside the callback.
pub use rove_core::Parameter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioConfig { pub sample_rate: u32, pub max_frames: usize }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrepareError { InvalidConfig, Unsupported }

pub trait Processor: Send {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError>;
    /// Equal-length stereo planes, in place. No allocations, locks, IO or panic.
    /// A processor must support any length from one to max_frames, and its
    /// output and state must be independent of block partitioning.
    fn process(&mut self, left: &mut [f32], right: &mut [f32]);
}

pub const TARGET: AudioConfig = AudioConfig { sample_rate: 48000, max_frames: 128 };
