//! Trusted processor interface. Preparation is outside the callback.
pub mod app;
pub mod midi;
pub mod signal;
pub use rove_core::Parameter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioConfig {
    pub sample_rate: u32,
    pub max_frames: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrepareError {
    InvalidConfig,
    Unsupported,
}

pub trait Processor: Send {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError>;
    /// Equal-length stereo planes, in place. No allocations, locks, IO or panic.
    /// A processor must support any length from one to max_frames, and its
    /// output and state must be independent of block partitioning.
    fn process(&mut self, left: &mut [f32], right: &mut [f32]);
    /// Real-time parameter update, called before a block. Reject unknown IDs,
    /// non-finite or out-of-range values without mutating state. Implementations
    /// must smooth audible changes where appropriate and may not allocate or block.
    fn set_parameter(&mut self, _local_id: u32, _value: f32) -> bool {
        false
    }

    /// Deliver a validated note at a sample boundary. Return false if unsupported.
    fn note(&mut self, _event: midi::NoteEvent) -> bool {
        false
    }
}

pub const TARGET: AudioConfig = AudioConfig {
    sample_rate: 48000,
    max_frames: 128,
};
