//! Bounded live cloud scheduler and stereo texture processor.
use crate::{
    diffusion::Diffuser,
    granular::MAX_DURATION,
    live_granular::{LiveError, LiveGranular, LiveSpec},
};
use rove_dsp::{finite_sample, stmlib::Random, Ramp};

#[derive(Clone, Copy, Debug)]
pub struct Schedule {
    pub grain: LiveSpec,
    /// Host frames between spawn attempts.
    pub period: u32,
    pub delay_jitter: u32,
    pub stereo_spread: f32,
    pub reverse_probability: f32,
}

impl Schedule {
    fn valid(self) -> bool {
        (1..=MAX_DURATION).contains(&self.period)
            && self.delay_jitter <= MAX_DURATION
            && (0.0..=1.0).contains(&self.stereo_spread)
            && (0.0..=1.0).contains(&self.reverse_probability)
            && (3..=MAX_DURATION).contains(&self.grain.duration)
            && (-4.0..=4.0).contains(&self.grain.speed)
            && self.grain.speed.abs() >= 0.125
            && (0.0..=1.0).contains(&self.grain.gain)
            && (-1.0..=1.0).contains(&self.grain.pan)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub spawned: u64,
    pub history_rejected: u64,
    pub full: u64,
}

pub struct Texture {
    live: LiveGranular,
    diffuser: Diffuser,
    random: Random,
    schedule: Option<Schedule>,
    countdown: u32,
    counts: Counts,
    resume_pending: bool,
    mix: Ramp,
}

impl Texture {
    pub fn new(rate: u32, capacity: usize, seed: u32) -> Option<Self> {
        Some(Self {
            live: LiveGranular::new(capacity)?,
            diffuser: Diffuser::new(rate)?,
            random: Random::new(seed),
            schedule: None,
            countdown: 0,
            counts: Counts::default(),
            resume_pending: false,
            mix: Ramp::new(1.0),
        })
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }

    pub fn frozen(&self) -> bool {
        self.live.frozen()
    }

    pub fn resume_pending(&self) -> bool {
        self.resume_pending
    }

    pub fn set_schedule(&mut self, schedule: Option<Schedule>) -> bool {
        if schedule.is_some_and(|s| !s.valid()) {
            return false;
        }
        if self.schedule.is_none() || schedule.is_none() {
            self.countdown = 0;
        }
        self.schedule = schedule;
        true
    }

    /// Freeze immediately. Resume waits for unsafe trajectories to finish.
    /// No new automatic grains start during that wait.
    pub fn request_freeze(&mut self, freeze: bool) {
        self.resume_pending = !self.live.set_frozen(freeze);
    }

    pub fn set_mix(&mut self, mix: f32, frames: u32) -> bool {
        (0.0..=1.0).contains(&mix) && self.mix.set(mix, frames)
    }

    pub fn set_diffusion(&mut self, coefficient: f32, mix: f32, frames: u32) -> bool {
        self.diffuser.set(coefficient, mix, frames)
    }

    pub fn set_feedback(&mut self, feedback: f32) -> bool {
        self.live.set_feedback(feedback)
    }

    pub fn set_cubic(&mut self, cubic: bool) {
        self.live.set_cubic(cubic);
    }

    /// Explicit grains are also paused while waiting to unfreeze.
    pub fn trigger(&mut self, grain: LiveSpec) -> Result<(), LiveError> {
        if self.resume_pending {
            return Err(LiveError::History);
        }
        self.live.spawn(grain)
    }

    fn schedule_tick(&mut self) {
        let Some(schedule) = self.schedule else {
            return;
        };
        if self.resume_pending {
            return;
        }
        if self.countdown > 0 {
            self.countdown -= 1;
            return;
        }
        self.countdown = schedule.period - 1;
        let mut grain = schedule.grain;
        let jitter =
            (2.0 * f64::from(self.random.unit()) - 1.0) * f64::from(schedule.delay_jitter);
        grain.delay = (f64::from(grain.delay) + jitter).clamp(0.0, f64::from(u32::MAX)) as u32;
        grain.pan = (grain.pan + (2.0 * self.random.unit() - 1.0) * schedule.stereo_spread)
            .clamp(-1.0, 1.0);
        let direction = self.random.unit();
        if schedule.reverse_probability == 1.0 || direction < schedule.reverse_probability {
            grain.speed = -grain.speed;
        }
        match self.live.spawn(grain) {
            Ok(()) => self.counts.spawned = self.counts.spawned.saturating_add(1),
            Err(LiveError::History | LiveError::Invalid) => {
                self.counts.history_rejected = self.counts.history_rejected.saturating_add(1);
            }
            Err(LiveError::Full) => self.counts.full = self.counts.full.saturating_add(1),
        }
    }

    /// Feedback stays inside the live capture loop, before diffusion.
    pub fn tick(&mut self, input: [f32; 2]) -> [f32; 2] {
        if self.resume_pending && self.live.set_frozen(false) {
            self.resume_pending = false;
        }
        self.schedule_tick();
        let dry = input.map(|x| finite_sample(x).clamp(-1.0, 1.0));
        let wet = self.diffuser.tick(self.live.tick(dry));
        let mix = self.mix.tick();
        let [l, r] = dry;
        let [wl, wr] = wet;
        [
            finite_sample(l * (1.0 - mix) + wl * mix),
            finite_sample(r * (1.0 - mix) + wr * mix),
        ]
    }
}
