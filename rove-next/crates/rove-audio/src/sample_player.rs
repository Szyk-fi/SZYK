//! Prepared sample bank with bounded layered voices and sustain loops.
//! Linear interpolation is a first migration slice, not legacy sinc parity.
use crate::sample::{Sample, MAX_SAMPLE_FRAMES};
use rove_dsp::Ramp;
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const MAX_ZONES: usize = 16;
pub const MAX_BANK_FRAMES: usize = MAX_SAMPLE_FRAMES * 4;
pub const VOICES: usize = 32;
pub const GAIN_ID: u32 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    OneShot,
    Gate,
    SustainLoop { start: usize, end: usize },
}

#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub sample: usize,
    pub root: u8,
    pub low: u8,
    pub high: u8,
    pub velocity_low: u8,
    pub velocity_high: u8,
    pub cents: f32,
    pub gain: f32,
    pub pan: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub mode: Mode,
}

impl Zone {
    pub fn full(sample: usize, root: u8) -> Self {
        Self {
            sample,
            root,
            low: 0,
            high: 127,
            velocity_low: 1,
            velocity_high: 127,
            cents: 0.0,
            gain: 1.0,
            pan: 0.0,
            attack_ms: 2.0,
            release_ms: 150.0,
            mode: Mode::Gate,
        }
    }

    fn valid(self, samples: &[Sample]) -> bool {
        let Some(sample) = samples.get(self.sample) else {
            return false;
        };
        self.root <= 127
            && self.low <= self.high
            && self.high <= 127
            && self.velocity_low >= 1
            && self.velocity_low <= self.velocity_high
            && self.velocity_high <= 127
            && (-1200.0..=1200.0).contains(&self.cents)
            && (0.0..=2.0).contains(&self.gain)
            && (-1.0..=1.0).contains(&self.pan)
            && (0.0..=10000.0).contains(&self.attack_ms)
            && (0.0..=10000.0).contains(&self.release_ms)
            && match self.mode {
                Mode::SustainLoop { start, end } => start < end && end <= sample.frames().len(),
                _ => true,
            }
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    active: bool,
    channel: u8,
    key: u8,
    zone: usize,
    position: f64,
    increment: f64,
    velocity: f32,
    envelope: f32,
    release_step: f32,
    released: bool,
    age: u64,
}

pub struct SamplePlayer {
    samples: Vec<Sample>,
    zones: Vec<Zone>,
    voices: [Voice; VOICES],
    increments: [[f64; 128]; MAX_ZONES],
    rate: u32,
    age: u64,
    initial_gain: f32,
    gain: Ramp,
    modulation: f32,
}

impl SamplePlayer {
    pub fn new(samples: Vec<Sample>, zones: Vec<Zone>) -> Option<Self> {
        if samples.is_empty()
            || samples.len() > MAX_ZONES
            || zones.is_empty()
            || zones.len() > MAX_ZONES
            || samples.iter().map(|s| s.frames().len()).sum::<usize>() > MAX_BANK_FRAMES
            || !zones.iter().all(|z| z.valid(&samples))
        {
            return None;
        }
        Some(Self {
            samples,
            zones,
            voices: [Voice::default(); VOICES],
            increments: [[0.0; 128]; MAX_ZONES],
            rate: 0,
            age: 0,
            initial_gain: 1.0,
            gain: Ramp::new(1.0),
            modulation: 0.0,
        })
    }

    fn start(&mut self, channel: u8, key: u8, velocity: u8) {
        for (index, zone) in self.zones.iter().enumerate() {
            if !(zone.low..=zone.high).contains(&key)
                || !(zone.velocity_low..=zone.velocity_high).contains(&velocity)
            {
                continue;
            }
            let slot = self.voices.iter().position(|v| !v.active).or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| (!v.released, v.age))
                    .map(|(i, _)| i)
            });
            if let Some(slot) = slot {
                self.age = self.age.saturating_add(1);
                self.voices[slot] = Voice {
                    active: true,
                    channel,
                    key,
                    zone: index,
                    increment: self.increments[index][usize::from(key)],
                    velocity: f32::from(velocity) / 127.0,
                    envelope: if zone.attack_ms == 0.0 { 1.0 } else { 0.0 },
                    age: self.age,
                    ..Voice::default()
                };
            }
        }
    }

    fn release(&mut self, channel: u8, key: Option<u8>) {
        for voice in &mut self.voices {
            if !voice.active
                || voice.channel != channel
                || key.is_some_and(|k| k != voice.key)
                || voice.released
            {
                continue;
            }
            let zone = self.zones[voice.zone];
            if key.is_some() && zone.mode == Mode::OneShot {
                continue;
            }
            voice.released = true;
            let frames = zone.release_ms * self.rate as f32 / 1000.0;
            if frames < 1.0 {
                voice.active = false;
            } else {
                voice.release_step = voice.envelope / frames;
            }
        }
    }
}

fn tick(voice: &mut Voice, zone: Zone, sample: &Sample, rate: u32) -> [f32; 2] {
    let frames = sample.frames();
    let position = voice.position;
    let index = position.floor() as usize;
    let Some(&[a, b]) = frames.get(index) else {
        voice.active = false;
        return [0.0; 2];
    };
    let looping = match zone.mode {
        Mode::SustainLoop { start, end } if !voice.released => Some((start, end)),
        _ => None,
    };
    let next = match looping {
        Some((start, end)) if index + 1 == end => start,
        _ => (index + 1).min(frames.len() - 1),
    };
    let [c, d] = frames[next];
    let fraction = (position - index as f64) as f32;
    let gain = voice.envelope * voice.velocity * zone.gain;
    let output = [
        (a + (c - a) * fraction) * gain * (1.0 - zone.pan.max(0.0)),
        (b + (d - b) * fraction) * gain * (1.0 + zone.pan.min(0.0)),
    ];
    voice.position += voice.increment;
    if let Some((start, end)) = looping {
        if voice.position >= end as f64 {
            voice.position = start as f64 + (voice.position - end as f64) % (end - start) as f64;
        }
    }
    if voice.released {
        voice.envelope = (voice.envelope - voice.release_step).max(0.0);
        if voice.envelope == 0.0 {
            voice.active = false;
        }
    } else if zone.attack_ms > 0.0 {
        voice.envelope = (voice.envelope + 1000.0 / (zone.attack_ms * rate as f32)).min(1.0);
    }
    output
}

impl Processor for SamplePlayer {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        for (index, zone) in self.zones.iter().enumerate() {
            let ratio = f64::from(self.samples[zone.sample].rate()) / f64::from(config.sample_rate);
            self.increments[index] = std::array::from_fn(|key| {
                ratio
                    * 2.0_f64.powf(
                        (key as f64 - f64::from(zone.root)) / 12.0 + f64::from(zone.cents) / 1200.0,
                    )
            });
        }
        self.rate = config.sample_rate;
        self.voices = [Voice::default(); VOICES];
        self.age = 0;
        self.gain = Ramp::new(self.initial_gain);
        self.modulation = 0.0;
        Ok(())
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
            } => self.start(channel, key, velocity),
            NoteEvent::Off { channel, key } => self.release(channel, Some(key)),
            NoteEvent::AllNotesOff { channel } => self.release(channel, None),
        }
        true
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if id != GAIN_ID || !(0.0..=1.0).contains(&value) {
            return false;
        }
        self.initial_gain = value;
        self.gain.set(value, self.rate / 200)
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

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let gain = (self.gain.tick() + self.modulation).clamp(0.0, 1.0);
            for voice in self.voices.iter_mut().filter(|v| v.active) {
                let zone = self.zones[voice.zone];
                let [a, b] = tick(voice, zone, &self.samples[zone.sample], self.rate);
                *l += a * gain;
                *r += b * gain;
            }
        }
    }
}
