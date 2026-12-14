//! Trusted audio-side preview adapter for the scalar MSFA voice pool.
//! Not registered in the cartridge catalog until the quality gate passes.
//! Native 64-frame rendering is cached, so MIDI and bend events take effect
//! at the next native boundary (0..63 samples of control latency).
pub use rove_dsp::msfa::{editor, factory, sysex, Patch as FmPatch, BANK_BYTES};
use rove_dsp::{
    msfa::{fm::BLOCK, poly::Pool, Patch},
    Ramp,
};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const GAIN_ID: u32 = 0;

pub struct FmInstrument {
    patch: Patch,
    pool: Option<Pool>,
    cache: [i64; BLOCK],
    cursor: usize,
    gain: Ramp,
    initial_gain: f32,
    modulation: f32,
    smoothing: u32,
}

impl FmInstrument {
    pub fn new(patch: Patch, gain: f32) -> Option<Self> {
        if !(0.0..=1.0).contains(&gain) {
            return None;
        }
        Some(Self {
            patch,
            pool: None,
            cache: [0; BLOCK],
            cursor: BLOCK,
            gain: Ramp::new(gain),
            initial_gain: gain,
            modulation: 0.0,
            smoothing: 0,
        })
    }

    /// New patch applies only to subsequent notes. No reprepare or allocation.
    pub fn select_patch(&mut self, patch: Patch) {
        self.patch = patch;
    }

    pub fn pitch_bend(&mut self, channel: u8, value: u16) -> bool {
        self.pool
            .as_mut()
            .is_some_and(|p| p.pitch_bend(channel, value))
    }

    pub fn active_voices(&self) -> usize {
        self.pool.as_ref().map_or(0, Pool::active)
    }
}

impl Processor for FmInstrument {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.pool = Some(Pool::new(config.sample_rate).ok_or(PrepareError::InvalidConfig)?);
        self.cache.fill(0);
        self.cursor = BLOCK;
        self.smoothing = config.sample_rate / 200;
        self.gain = Ramp::new(self.initial_gain);
        self.modulation = 0.0;
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(pool) = &mut self.pool else {
            return;
        };
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if self.cursor == BLOCK {
                self.cache = pool.render().unwrap_or([0; BLOCK]);
                self.cursor = 0;
            }
            let sample = self.cache.get(self.cursor).copied().unwrap_or(0) as f32 / 67_108_864.0;
            self.cursor += 1;
            let gain = (self.gain.tick() + self.modulation).clamp(0.0, 1.0);
            let sample = sample / (1.0 + sample.abs()) * gain;
            *l += sample;
            *r += sample;
        }
    }

    fn note(&mut self, event: NoteEvent) -> bool {
        if !event.valid() {
            return false;
        }
        let Some(pool) = &mut self.pool else {
            return false;
        };
        match event {
            NoteEvent::On {
                channel,
                key,
                velocity,
            } => pool.note_on(&self.patch, channel, key, velocity),
            NoteEvent::Off { channel, key } => pool.note_off(channel, key),
            NoteEvent::AllNotesOff { channel } => pool.all_notes_off(channel),
        }
    }

    fn supports_modulation(&self, id: u32) -> bool {
        id == GAIN_ID
    }

    fn set_modulation(&mut self, id: u32, offset: f32) -> bool {
        if id != GAIN_ID || !(-1.0..=1.0).contains(&offset) {
            return false;
        }
        self.modulation = offset;
        true
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if id != GAIN_ID || !(0.0..=1.0).contains(&value) {
            return false;
        }
        self.initial_gain = value;
        self.gain.set(value, self.smoothing)
    }
}
