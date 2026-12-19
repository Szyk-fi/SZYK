//! Trusted processor interface. Preparation is outside the callback.
pub mod app;
pub mod media;
pub mod midi;
pub mod percussion;
pub mod profile;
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

    /// Read-only status the processor publishes for its own app's screen,
    /// such as a looper track's position. Ids are the processor's own and
    /// separate from parameter ids; unknown ids answer None. Called from
    /// the thread that owns the processor, between blocks; must not
    /// allocate, block or change state.
    fn report(&self, _id: u32) -> Option<f32> {
        None
    }

    /// Hand the processor a long track for one of its slots (a DJ deck).
    /// Called from the owning thread between blocks, never inside process.
    /// Returns the track the slot held before, so the caller drops it off
    /// the audio path; refuses (giving the track back) when the processor
    /// has no such slot.
    /// A copy of what one of the processor's slots holds (a recorded
    /// loop), for saving. Called from the owning thread between blocks,
    /// never inside process; it may allocate the copy. None when the slot
    /// is empty or unknown.
    fn export(&self, _slot: u32) -> Option<media::Track> {
        None
    }

    fn load(
        &mut self,
        _slot: u32,
        track: media::Shared,
    ) -> Result<Option<media::Shared>, media::Shared> {
        Err(track)
    }
}

pub const TARGET: AudioConfig = AudioConfig {
    sample_rate: rove_core::device::AUDIO_RATE,
    max_frames: rove_core::device::AUDIO_FRAMES,
};
