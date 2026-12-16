//! Shared bounded live-grain adapter with distinct Clouds and Beads schedulers.
//! Original ROVE capture and interpolation; not upstream buffer/quality parity.
use crate::{
    diffusion::Diffuser,
    granular::{Envelope, MAX_GRAINS},
    live_granular::{LiveError, LiveGranular, LiveSpec},
    texture::Counts,
};
use rove_dsp::{
    beads::{self, Density, PulseTrain},
    clouds,
    stmlib::{units::semitones_to_ratio, Random},
    Ramp,
};
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub const MIX: u32 = 0;
pub const SIZE: u32 = 1;
pub const DENSITY: u32 = 2;
pub const POSITION: u32 = 3;
pub const PITCH: u32 = 4;
pub const FEEDBACK: u32 = 5;
pub const DIFFUSION: u32 = 6;
pub const FREEZE: u32 = 7;
pub const SPREAD: u32 = 8;
pub const REVERSE: u32 = 9;
pub const SHAPE: u32 = 10;
pub const RANDOM: u32 = 11;
pub const SEED: u32 = 12;
pub const BOUNDS: [(f32, f32, f32); 13] = [
    (0.0, 1.0, 0.5),
    (0.0, 1.0, 0.4),
    (0.0, 1.0, 0.35),
    (0.0, 1.0, 0.25),
    (-24.0, 24.0, 0.0),
    (0.0, 0.95, 0.15),
    (0.0, 1.0, 0.2),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.75),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.5),
    (0.0, 1.0, 0.15),
    (0.0, 1.0, 0.0),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Cloud,
    Bead,
}

#[derive(Clone, Copy)]
struct Settings {
    duration: u32,
    speed: f64,
    overlap: f32,
    density: Density,
}

impl Settings {
    fn new(family: Family, values: &[f32; 13], rate: u32) -> Option<Self> {
        let size = values[SIZE as usize];
        let duration = match family {
            Family::Cloud => clouds::grain_size(size, rate)?,
            Family::Bead => ((0.015 + 0.485 * size * size) * rate as f32) as u32,
        };
        let speed = f64::from(semitones_to_ratio(values[PITCH as usize])?).clamp(0.25, 4.0);
        Some(Self {
            duration: duration.max(3),
            speed,
            overlap: clouds::overlap(values[DENSITY as usize], MAX_GRAINS)?,
            density: beads::density(values[DENSITY as usize])?,
        })
    }
}

pub const CAPTURE_SECONDS: usize = 4;

pub fn buffer_bytes(rate: u32) -> u64 {
    u64::from(rate) * CAPTURE_SECONDS as u64 * 8
        + crate::diffusion::buffer_bytes(rate)
        + std::mem::size_of::<GrainEffect>() as u64
}

/// Conservative read-before-write bounds, including the remaining write
/// trajectory. Position zero is the newest legal start, one the oldest.
pub fn delay_for(
    history: usize,
    duration: u32,
    speed: f64,
    frozen: bool,
    position: f32,
) -> Option<u32> {
    if duration < 3
        || !(-4.0..=4.0).contains(&speed)
        || speed.abs() < 0.125
        || !(0.0..=1.0).contains(&position)
    {
        return None;
    }
    let span = (f64::from(duration - 1) * speed.abs()).ceil() as usize;
    let reserve = if frozen { 0 } else { duration as usize };
    let max = history.checked_sub(1 + reserve + if speed < 0.0 { span } else { 0 })?;
    let min = if speed > 0.0 { span } else { 0 };
    if min > max {
        return None;
    }
    u32::try_from(min + ((max - min) as f64 * f64::from(position)) as usize).ok()
}

pub struct GrainEffect {
    family: Family,
    values: [f32; 13],
    live: Option<LiveGranular>,
    diffuser: Option<Diffuser>,
    settings: Option<Settings>,
    rate: u32,
    seed: u32,
    random: Random,
    pulses: PulseTrain,
    phase: f32,
    trigger: bool,
    resume: bool,
    mix: Ramp,
    feedback: Ramp,
    counts: Counts,
}

impl GrainEffect {
    pub fn new(family: Family, seed: u32) -> Self {
        Self {
            family,
            values: BOUNDS.map(|(_, _, v)| v),
            live: None,
            diffuser: None,
            settings: None,
            rate: 0,
            seed,
            random: Random::new(seed),
            pulses: PulseTrain::new(seed ^ 0x4245_4144),
            phase: 0.0,
            trigger: false,
            resume: false,
            mix: Ramp::new(0.5),
            feedback: Ramp::new(0.15),
            counts: Counts::default(),
        }
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }

    pub fn frozen(&self) -> bool {
        self.live.as_ref().is_some_and(LiveGranular::frozen)
    }

    fn schedule(&mut self, settings: Settings, active: usize) -> bool {
        let manual = std::mem::take(&mut self.trigger);
        match self.family {
            Family::Bead => self.pulses.tick(settings.density, self.rate, manual),
            Family::Cloud => {
                let probability = settings.overlap / settings.duration as f32;
                if self.values[RANDOM as usize] < 0.5 {
                    self.phase += probability;
                    if manual || self.phase >= 1.0 {
                        self.phase = 0.0;
                        true
                    } else {
                        false
                    }
                } else {
                    self.phase = 0.0;
                    manual
                        || ((active as f32) < settings.overlap && self.random.unit() < probability)
                }
            }
        }
    }

    fn grain(&mut self, settings: Settings, history: usize, frozen: bool) -> Option<LiveSpec> {
        let random = self.values[RANDOM as usize];
        let position =
            (self.values[POSITION as usize] + random * (self.random.unit() - 0.5)).clamp(0.0, 1.0);
        let speed = if self.random.unit() < self.values[REVERSE as usize]
            || self.values[REVERSE as usize] == 1.0
        {
            -settings.speed
        } else {
            settings.speed
        };
        let envelope = match self.values[SHAPE as usize] {
            v if v < 0.33 => Envelope::Triangle,
            v if v < 0.67 => Envelope::Hann,
            _ => Envelope::Parabolic,
        };
        Some(LiveSpec {
            delay: delay_for(history, settings.duration, speed, frozen, position)?,
            duration: settings.duration,
            speed,
            gain: 0.8,
            pan: (2.0 * self.random.unit() - 1.0) * self.values[SPREAD as usize],
            envelope,
        })
    }

    fn tick(&mut self, input: [f32; 2]) -> [f32; 2] {
        let Some(settings) = self.settings else {
            return input;
        };
        if self.resume
            && self
                .live
                .as_mut()
                .is_some_and(|live| live.set_frozen(false))
        {
            self.resume = false;
        }
        let Some(live) = &self.live else {
            return input;
        };
        let (history, frozen, active) = (live.captured(), live.frozen(), live.active());
        if !self.resume && self.schedule(settings, active) {
            let grain = self.grain(settings, history, frozen);
            let result = grain
                .ok_or(LiveError::History)
                .and_then(|spec| self.live.as_mut().ok_or(LiveError::History)?.spawn(spec));
            match result {
                Ok(()) => self.counts.spawned = self.counts.spawned.saturating_add(1),
                Err(LiveError::Full) => self.counts.full = self.counts.full.saturating_add(1),
                Err(LiveError::History | LiveError::Invalid) => {
                    self.counts.history_rejected = self.counts.history_rejected.saturating_add(1);
                }
            }
        }
        let Some(live) = &mut self.live else {
            return input;
        };
        live.set_feedback(self.feedback.tick());
        let dry = input.map(|v| rove_dsp::finite_sample(v).clamp(-1.0, 1.0));
        let wet = live.tick(dry);
        let wet = self.diffuser.as_mut().map_or(wet, |d| d.tick(wet));
        let mix = self.mix.tick();
        [
            dry[0] * (1.0 - mix) + wet[0] * mix,
            dry[1] * (1.0 - mix) + wet[1] * mix,
        ]
    }
}

impl Processor for GrainEffect {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        let rate = config.sample_rate;
        if !(8000..=192000).contains(&rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let mut live = LiveGranular::new(rate as usize * CAPTURE_SECONDS)
            .ok_or(PrepareError::InvalidConfig)?;
        let mut diffuser = Diffuser::new(rate).ok_or(PrepareError::InvalidConfig)?;
        let settings =
            Settings::new(self.family, &self.values, rate).ok_or(PrepareError::InvalidConfig)?;
        live.set_cubic(true);
        live.set_frozen(self.values[FREEZE as usize] >= 0.5);
        diffuser.set(0.5, self.values[DIFFUSION as usize], 0);
        self.live = Some(live);
        self.diffuser = Some(diffuser);
        self.settings = Some(settings);
        self.rate = rate;
        self.random = Random::new(self.seed);
        self.pulses = PulseTrain::new(self.seed ^ 0x4245_4144);
        self.mix = Ramp::new(self.values[MIX as usize]);
        self.feedback = Ramp::new(self.values[FEEDBACK as usize]);
        self.counts = Counts::default();
        self.phase = 0.0;
        self.resume = false;
        self.trigger = false;
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            [*l, *r] = self.tick([*l, *r]);
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let Some(&(min, max, _)) = BOUNDS.get(id as usize) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        let mut candidate = self.values;
        candidate[id as usize] = value;
        if self.rate != 0 {
            let Some(settings) = Settings::new(self.family, &candidate, self.rate) else {
                return false;
            };
            self.settings = Some(settings);
            let smoothing = self.rate / 100;
            match id {
                MIX => {
                    self.mix.set(value, smoothing);
                }
                FEEDBACK => {
                    self.feedback.set(value, smoothing);
                }
                DIFFUSION => {
                    if let Some(diffuser) = &mut self.diffuser {
                        diffuser.set(0.5, value, smoothing);
                    }
                }
                FREEZE => {
                    if let Some(live) = &mut self.live {
                        self.resume = !live.set_frozen(value >= 0.5);
                    }
                }
                SEED => {
                    self.trigger |= value >= 0.5 && self.values[SEED as usize] < 0.5;
                }
                _ => {}
            }
        }
        self.values = candidate;
        true
    }
}
