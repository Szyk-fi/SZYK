//! Trusted processor interface. Preparation is outside the callback.
pub mod app;
pub mod midi;
pub mod percussion;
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

/// Optional prepared phrase storage. Only access on the non-callback control
/// plane, with rendering paused; snapshots may allocate and copy audio.
#[derive(Clone, Debug, PartialEq)]
pub struct PhraseAudio {
    pub sample_rate: u32,
    pub frames: Vec<[f32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhraseState {
    Empty,
    Recording,
    Playing,
    Overdub,
    Stopped,
}

pub trait Processor: Send {
    /// An optional phrase recorder's current status and length.
    fn phrase_status(&self) -> Option<(PhraseState, usize)> {
        None
    }

    /// Export a completed, mixed-down stereo phrase outside rendering.
    /// None means unsupported, unprepared, or currently recording.
    fn export_phrase(&self) -> Option<PhraseAudio> {
        None
    }

    /// Restore a complete phrase outside rendering. Reject invalid data
    /// without altering the current phrase. A successful import is stopped.
    fn import_phrase(&mut self, _audio: &PhraseAudio) -> bool {
        false
    }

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

    /// Opt in only when the processor can accept a signed normalized offset
    /// on every sample, independently of its stored base parameter.
    fn supports_modulation(&self, _local_id: u32) -> bool {
        false
    }

    /// The offset replaces the previous offset; zero removes modulation.
    /// Clamp the effective normalized value after adding the smoothed base.
    /// A supported parameter must accept every finite offset in [-1, 1].
    fn set_modulation(&mut self, _local_id: u32, _offset: f32) -> bool {
        false
    }

    /// Explicit opt-in for lane-tagged, pitch/pan-aware percussion strikes.
    fn supports_percussion(&self) -> bool {
        false
    }

    /// Deliver a validated one-shot strike. No allocation, locks or IO.
    /// A prepared supporting processor must accept every valid strike.
    fn percussion(&mut self, _strike: percussion::Strike) -> bool {
        false
    }

    /// Deliver a validated note at a sample boundary. Return false if unsupported.
    fn note(&mut self, _event: midi::NoteEvent) -> bool {
        false
    }
}

pub const TARGET: AudioConfig = AudioConfig {
    sample_rate: rove_core::device::AUDIO_RATE,
    max_frames: rove_core::device::AUDIO_FRAMES,
};
