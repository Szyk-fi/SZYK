//! Reference instrument for validating the SDK, not a migrated ROVE product app.
use rove_dsp::{voice::VoiceBank, Ramp};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const POLYPHONY: usize = 16;
pub const GAIN_ID: u32 = 0;

/// Triangle voice bank with 5 ms attack, 50 ms release and smoothed gain.
/// Frequency lookup is prepared outside the callback.
pub struct ReferenceSynth {
    voices: VoiceBank<POLYPHONY>,
    increments: [f64; 128],
    gain: Ramp,
    initial_gain: f32,
    modulation: f32,
    smoothing: u32,
}

impl Default for ReferenceSynth {
    fn default() -> Self {
        Self {
            voices: VoiceBank::new(0, 0),
            increments: [0.0; 128],
            gain: Ramp::new(0.5),
            initial_gain: 0.5,
            modulation: 0.0,
            smoothing: 0,
        }
    }
}

impl ReferenceSynth {
    pub fn with_gain(gain: f32) -> Option<Self> {
        if !(0.0..=1.0).contains(&gain) {
            return None;
        }
        Some(Self {
            initial_gain: gain,
            gain: Ramp::new(gain),
            ..Self::default()
        })
    }
}

impl Processor for ReferenceSynth {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if config.sample_rate < 8000 || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let rate = f64::from(config.sample_rate);
        self.increments =
            std::array::from_fn(|key| 440.0 * 2.0_f64.powf((key as f64 - 69.0) / 12.0) / rate);
        self.smoothing = (rate * 0.005).round() as u32;
        self.voices = VoiceBank::new(self.smoothing, (rate * 0.05).round() as u32);
        self.gain = Ramp::new(self.initial_gain);
        self.modulation = 0.0;
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let gain = (self.gain.tick() + self.modulation).clamp(0.0, 1.0);
            let sample = self.voices.tick() * gain;
            *l += sample;
            *r += sample;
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

    fn note(&mut self, event: NoteEvent) -> bool {
        if !event.valid() {
            return false;
        }
        match event {
            NoteEvent::On {
                channel,
                key,
                velocity,
            } => self
                .increments
                .get(usize::from(key))
                .is_some_and(|&increment| self.voices.note_on(channel, key, velocity, increment)),
            NoteEvent::Off { channel, key } => self.voices.note_off(channel, key),
            NoteEvent::AllNotesOff { channel } => self.voices.all_notes_off(channel),
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if id != GAIN_ID || !(0.0..=1.0).contains(&value) {
            return false;
        }
        self.initial_gain = value;
        self.gain.set(value, self.smoothing)
    }
}
