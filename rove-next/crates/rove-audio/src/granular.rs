//! Original bounded granular sample engine for immutable decoded media.
//! Prepare off-thread. Rendering and grain scheduling reuse fixed state.
//! This is not a live capture ring or a complete Clouds/Beads port.

use crate::sample::Sample;
use rove_dsp::{finite_sample, stmlib::Random};

pub const MAX_GRAINS: usize = 64;
pub(crate) const WINDOW_STEPS: usize = 1024;
pub(crate) const MAX_DURATION: u32 = 768_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Envelope {
    Triangle,
    #[default]
    Hann,
    Parabolic,
}

#[derive(Clone, Copy, Debug)]
pub struct GrainSpec {
    /// Source frame coordinate. Grain playback wraps around the sample.
    pub position: f64,
    /// Host output frames, including zero-amplitude start and end.
    pub duration: u32,
    /// Signed playback ratio relative to the source sample rate.
    pub speed: f64,
    pub gain: f32,
    /// Stereo balance, -1 left, +1 right.
    pub pan: f32,
    pub envelope: Envelope,
}

impl GrainSpec {
    fn valid(self, length: usize) -> bool {
        (0.0..length as f64).contains(&self.position)
            && (3..=MAX_DURATION).contains(&self.duration)
            && (-4.0..=4.0).contains(&self.speed)
            && self.speed.abs() >= 0.125
            && (0.0..=1.0).contains(&self.gain)
            && (-1.0..=1.0).contains(&self.pan)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Cloud {
    pub grain: GrainSpec,
    /// Fixed sample-counted spacing. At most one automatic spawn per tick.
    pub period: u32,
    pub position_jitter: f64,
    /// Additive playback-ratio variation, clamped within legal magnitude.
    pub speed_jitter: f64,
    pub stereo_spread: f32,
    pub reverse_probability: f32,
}

impl Cloud {
    fn valid(self, length: usize) -> bool {
        self.grain.valid(length)
            && (1..=MAX_DURATION).contains(&self.period)
            && (0.0..=length as f64).contains(&self.position_jitter)
            && (0.0..=1.0).contains(&self.speed_jitter)
            && (0.0..=1.0).contains(&self.stereo_spread)
            && (0.0..=1.0).contains(&self.reverse_probability)
    }
}

#[derive(Clone, Copy, Default)]
struct Grain {
    active: bool,
    position: f64,
    increment: f64,
    age: u32,
    duration: u32,
    left_gain: f32,
    right_gain: f32,
    envelope: Envelope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnError {
    Invalid,
    Full,
}

pub struct Granular {
    sample: Sample,
    rate_ratio: f64,
    grains: [Grain; MAX_GRAINS],
    hann: [f32; WINDOW_STEPS + 1],
    random: Random,
    cloud: Option<Cloud>,
    countdown: u32,
    dropped: u64,
}

impl Granular {
    pub fn new(sample: Sample, host_rate: u32, seed: u32) -> Option<Self> {
        if !(8000..=192000).contains(&host_rate) {
            return None;
        }
        let rate_ratio = f64::from(sample.rate()) / f64::from(host_rate);
        let hann = prepare_hann();
        Some(Self {
            sample,
            rate_ratio,
            grains: [Grain::default(); MAX_GRAINS],
            hann,
            random: Random::new(seed),
            cloud: None,
            countdown: 0,
            dropped: 0,
        })
    }

    pub fn active(&self) -> usize {
        self.grains.iter().filter(|g| g.active).count()
    }

    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Reject new grains when full rather than truncating an audible grain.
    pub fn spawn(&mut self, spec: GrainSpec) -> Result<(), SpawnError> {
        if !spec.valid(self.sample.frames().len()) {
            return Err(SpawnError::Invalid);
        }
        let Some(slot) = self.grains.iter_mut().find(|g| !g.active) else {
            self.dropped = self.dropped.saturating_add(1);
            return Err(SpawnError::Full);
        };
        *slot = Grain {
            active: true,
            position: spec.position,
            increment: spec.speed * self.rate_ratio,
            age: 0,
            duration: spec.duration,
            left_gain: spec.gain * (1.0 - spec.pan.max(0.0)),
            right_gain: spec.gain * (1.0 + spec.pan.min(0.0)),
            envelope: spec.envelope,
        };
        Ok(())
    }

    /// Configure future automatic grains without changing active ones.
    /// Disabling the cloud lets existing grains finish naturally.
    /// Changes to an enabled cloud retain its current countdown.
    pub fn set_cloud(&mut self, cloud: Option<Cloud>) -> bool {
        if cloud.is_some_and(|c| !c.valid(self.sample.frames().len())) {
            return false;
        }
        if self.cloud.is_none() || cloud.is_none() {
            self.countdown = 0;
        }
        self.cloud = cloud;
        true
    }

    pub fn reset(&mut self, seed: u32) {
        self.grains.fill(Grain::default());
        self.random = Random::new(seed);
        self.countdown = 0;
        self.dropped = 0;
    }

    fn schedule(&mut self) {
        let Some(cloud) = self.cloud else {
            return;
        };
        if self.countdown > 0 {
            self.countdown -= 1;
            return;
        }
        self.countdown = cloud.period - 1;
        let mut spec = cloud.grain;
        let length = self.sample.frames().len() as f64;
        let position_offset = 2.0 * f64::from(self.random.unit()) - 1.0;
        let speed_offset = 2.0 * f64::from(self.random.unit()) - 1.0;
        let pan_offset = 2.0 * self.random.unit() - 1.0;
        spec.position = wrap(
            spec.position + position_offset * cloud.position_jitter,
            length,
        );
        let magnitude = (spec.speed.abs() + speed_offset * cloud.speed_jitter).clamp(0.125, 4.0);
        let reverse =
            cloud.reverse_probability == 1.0 || self.random.unit() < cloud.reverse_probability;
        spec.speed = magnitude.copysign(if reverse { -spec.speed } else { spec.speed });
        spec.pan = (spec.pan + pan_offset * cloud.stereo_spread).clamp(-1.0, 1.0);
        // Full pool is counted in spawn; no queue or voice stealing.
        let _ = self.spawn(spec);
    }

    /// Render one stereo frame. Linear interpolation is not band-limited
    /// for upward pitch shifting. The sum is not clipped or auto-normalized;
    /// the host must budget per-grain gain and provide output protection.
    pub fn tick(&mut self) -> [f32; 2] {
        self.schedule();
        let frames = self.sample.frames();
        let mut output = [0.0; 2];
        for grain in self.grains.iter_mut().filter(|g| g.active) {
            let position = grain.position;
            let index = position as usize;
            let next = if index + 1 == frames.len() {
                0
            } else {
                index + 1
            };
            let fraction = (position - index as f64) as f32;
            let [l, r] = frames[index];
            let [nl, nr] = frames[next];
            let phase = f64::from(grain.age) / f64::from(grain.duration - 1);
            let weight = envelope(&self.hann, grain.envelope, phase);
            output[0] += (l + (nl - l) * fraction) * weight * grain.left_gain;
            output[1] += (r + (nr - r) * fraction) * weight * grain.right_gain;
            grain.position = wrap(position + grain.increment, frames.len() as f64);
            grain.age += 1;
            grain.active = grain.age < grain.duration;
        }
        output.map(finite_sample)
    }
}

fn wrap(position: f64, length: f64) -> f64 {
    let wrapped = position.rem_euclid(length);
    // Floating point remainder can round to the divisor.
    if wrapped >= length {
        0.0
    } else {
        wrapped
    }
}

pub(crate) fn envelope(hann: &[f32; WINDOW_STEPS + 1], shape: Envelope, phase: f64) -> f32 {
    match shape {
        Envelope::Triangle => (1.0 - (2.0 * phase - 1.0).abs()) as f32,
        Envelope::Parabolic => (4.0 * phase * (1.0 - phase)) as f32,
        Envelope::Hann => {
            let position = phase * WINDOW_STEPS as f64;
            let index = (position as usize).min(WINDOW_STEPS - 1);
            let fraction = (position - index as f64) as f32;
            hann[index] + (hann[index + 1] - hann[index]) * fraction
        }
    }
}

pub(crate) fn prepare_hann() -> [f32; WINDOW_STEPS + 1] {
    std::array::from_fn(|i| {
        let phase = core::f64::consts::TAU * i as f64 / WINDOW_STEPS as f64;
        (0.5 - 0.5 * phase.cos()) as f32
    })
}
