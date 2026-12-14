//! Eight-lane, four voices per lane, note-driven percussion processor.
//! The Foundry sequencer is separate work.
use super::{
    lanes::{Lane, LaneBank},
    space::{self, Sends},
    Hit, Source, Voice,
};
use rove_dsp::Ramp;
use rove_sdk::{midi::NoteEvent, percussion::Strike, AudioConfig, PrepareError, Processor};

pub const LANES: usize = 8;
pub const VOICES_PER_LANE: usize = 4;
pub const GAIN: u32 = 0;
pub const MATERIAL: u32 = 1;
pub const SIZE: u32 = 2;
pub const DAMP: u32 = 3;
pub const GRIT: u32 = 4;
pub const DEFAULT_SOURCES: [Source; LANES] = [
    Source::Thump,
    Source::Skin,
    Source::Bar,
    Source::Plate,
    Source::Bowl,
    Source::Skin,
    Source::Bar,
    Source::Thump,
];

#[derive(Clone, Copy)]
pub struct Settings {
    pub sources: [Source; LANES],
    pub gain: f32,
    pub material: f32,
    pub size: f32,
    pub damp: f32,
    pub grit: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sources: DEFAULT_SOURCES,
            gain: 0.7,
            material: 0.5,
            size: 0.5,
            damp: 0.3,
            grit: 0.2,
        }
    }
}

#[derive(Default)]
struct Slot {
    voice: Voice,
    channel: u8,
    scatter: f32,
}

pub struct Kit {
    settings: Settings,
    lanes: Option<LaneBank>,
    sends: Option<Sends>,
    voices: [[Slot; VOICES_PER_LANE]; LANES],
    tuning: [f32; 128],
    rate: u32,
    seed: u32,
    gain: Ramp,
    modulation: f32,
}

impl Kit {
    pub fn new(settings: Settings) -> Option<Self> {
        if ![
            settings.gain,
            settings.material,
            settings.size,
            settings.damp,
            settings.grit,
        ]
        .iter()
        .all(|v| (0.0..=1.0).contains(v))
        {
            return None;
        }
        Some(Self {
            settings,
            lanes: None,
            sends: None,
            voices: std::array::from_fn(|_| std::array::from_fn(|_| Slot::default())),
            tuning: [0.0; 128],
            rate: 0,
            seed: 0,
            gain: Ramp::new(settings.gain),
            modulation: 0.0,
        })
    }

    pub fn with_lanes(gain: f32, lanes: [Lane; LANES]) -> Option<Self> {
        let mut kit = Self::new(Settings {
            gain,
            ..Settings::default()
        })?;
        kit.lanes = Some(LaneBank::new(lanes)?);
        Some(kit)
    }

    pub fn with_space(
        gain: f32,
        lanes: [Lane; LANES],
        settings: space::Settings,
        sends: [[f32; 2]; LANES],
    ) -> Option<Self> {
        let mut kit = Self::with_lanes(gain, lanes)?;
        kit.sends = Some(Sends::new(settings, sends)?);
        Some(kit)
    }

    fn hit(&mut self, channel: u8, key: u8, velocity: u8) {
        // Legacy lane-note mapping. Chromatic notes use lane 1 until
        // a native selected-lane control is added.
        let (lane, ratio) = if (36..44).contains(&key) {
            (usize::from(key - 36), 1.0)
        } else if key >= 48 {
            (0, self.tuning[usize::from(key)])
        } else {
            return;
        };
        self.fire(lane, channel, f32::from(velocity) / 127.0, ratio, 0.0);
    }

    fn fire(&mut self, lane: usize, channel: u8, velocity: f32, ratio: f32, pan: f32) -> bool {
        let settings = self.lanes.as_ref().map_or_else(
            || Lane {
                material: self.settings.material,
                size: self.settings.size,
                damp: self.settings.damp,
                grit: self.settings.grit,
                ..Lane::new(self.settings.sources[lane])
            },
            |bank| bank.lane(lane),
        );
        let source = settings.source;
        let ratio = ratio * 2_f32.powf((settings.pitch - 0.5) * 4.0);
        let voices = &mut self.voices[lane];
        let index = voices
            .iter()
            .position(|slot| !slot.voice.active())
            .or_else(|| {
                voices
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| a.voice.level().total_cmp(&b.voice.level()))
                    .map(|(i, _)| i)
            });
        if let Some(index) = index {
            self.seed = self.seed.wrapping_add(1);
            let hit = Hit {
                source,
                frequency: (source.base_hz() * ratio).clamp(20.0, self.rate as f32 * 0.45),
                velocity,
                material: settings.material,
                size: settings.size,
                damp: settings.damp,
                grit: settings.grit,
                seed: self.seed,
            };
            if voices[index].voice.trigger(hit, self.rate) {
                voices[index].channel = channel;
                voices[index].scatter = pan;
                return true;
            }
        }
        false
    }
}

impl Processor for Kit {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.rate = config.sample_rate;
        self.tuning = std::array::from_fn(|key| 2_f32.powf((key as f32 - 60.0) / 12.0));
        self.voices = std::array::from_fn(|_| std::array::from_fn(|_| Slot::default()));
        self.seed = 0;
        self.gain = Ramp::new(self.settings.gain);
        self.modulation = 0.0;
        if let Some(bank) = &mut self.lanes {
            bank.reset();
        }
        if let Some(sends) = &mut self.sends {
            if !sends.prepare(self.rate) {
                return Err(PrepareError::InvalidConfig);
            }
        }
        Ok(())
    }

    fn supports_percussion(&self) -> bool {
        self.lanes.is_some()
    }

    fn percussion(&mut self, strike: Strike) -> bool {
        if self.rate == 0 || !self.supports_percussion() || !strike.valid() {
            return false;
        }
        self.fire(
            usize::from(strike.lane),
            strike.channel,
            strike.velocity,
            2_f32.powf(strike.semitones / 12.0),
            strike.pan,
        )
    }

    fn note(&mut self, event: NoteEvent) -> bool {
        if self.rate == 0 || !event.valid() {
            return false;
        }
        match event {
            NoteEvent::On {
                channel,
                key,
                velocity,
            } => self.hit(channel, key, velocity),
            NoteEvent::Off { .. } => {}
            NoteEvent::AllNotesOff { channel } => {
                for slot in self.voices.iter_mut().flatten() {
                    if slot.channel == channel {
                        slot.voice.stop();
                    }
                }
            }
        }
        true
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if id >= space::FIRST_SEND {
            return self
                .sends
                .as_mut()
                .is_some_and(|s| s.set(id, value, self.rate));
        }
        if id >= super::lanes::FIRST {
            return self
                .lanes
                .as_mut()
                .is_some_and(|bank| bank.set(id, value, self.rate));
        }
        if !(0.0..=1.0).contains(&value) {
            return false;
        }
        match id {
            GAIN => {
                self.settings.gain = value;
                return self.gain.set(value, self.rate / 200);
            }
            MATERIAL => self.settings.material = value,
            SIZE => self.settings.size = value,
            DAMP => self.settings.damp = value,
            GRIT => self.settings.grit = value,
            _ => return false,
        }
        true
    }

    fn supports_modulation(&self, id: u32) -> bool {
        id == GAIN
    }

    fn set_modulation(&mut self, id: u32, offset: f32) -> bool {
        if id != GAIN || !(-1.0..=1.0).contains(&offset) {
            return false;
        }
        self.modulation = offset;
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let gain = (self.gain.tick() + self.modulation).clamp(0.0, 1.0);
            if let Some(bank) = &mut self.lanes {
                let samples = std::array::from_fn(|i| {
                    std::array::from_fn(|j| {
                        let slot = &mut self.voices[i][j];
                        (slot.voice.tick(), slot.scatter)
                    })
                });
                let ((mut a, mut b), mono) = bank.mix(samples);
                if let Some(sends) = &mut self.sends {
                    let (wet_l, wet_r) = sends.tick(mono);
                    a += wet_l;
                    b += wet_r;
                }
                *l += (a * 0.25).tanh() * gain;
                *r += (b * 0.25).tanh() * gain;
            } else {
                let mut sum = 0.0;
                for slot in self.voices.iter_mut().flatten() {
                    sum += slot.voice.tick();
                }
                let sample = (sum * 0.25).tanh() * gain;
                *l += sample;
                *r += sample;
            }
        }
    }
}
