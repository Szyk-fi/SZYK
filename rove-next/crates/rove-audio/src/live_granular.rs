//! Live granular capture. Read before write, with protected trajectories.
use crate::{
    capture::Capture,
    granular::{envelope, prepare_hann, Envelope, MAX_DURATION, MAX_GRAINS, WINDOW_STEPS},
};
use rove_dsp::finite_sample;

#[derive(Clone, Copy, Debug)]
pub struct LiveSpec {
    /// Age relative to newest recorded sample.
    pub delay: u32,
    pub duration: u32,
    pub speed: f64,
    pub gain: f32,
    pub pan: f32,
    pub envelope: Envelope,
}

impl LiveSpec {
    fn valid(self) -> bool {
        (3..=MAX_DURATION).contains(&self.duration)
            && (-4.0..=4.0).contains(&self.speed)
            && self.speed.abs() >= 0.125
            && (0.0..=1.0).contains(&self.gain)
            && (-1.0..=1.0).contains(&self.pan)
    }
}

#[derive(Clone, Copy, Default)]
struct Grain {
    active: bool,
    start: u64,
    age: u32,
    spec: Option<LiveSpec>,
}

impl Grain {
    fn coordinate(self, age: u32) -> Option<(u64, f32)> {
        let delta = f64::from(age) * self.spec?.speed;
        let floor = delta.floor();
        let sequence = self.start.checked_add_signed(floor as i64)?;
        let fraction = (delta - floor) as f32;
        if fraction >= 1.0 {
            Some((sequence.checked_add(1)?, 0.0))
        } else {
            Some((sequence, fraction))
        }
    }

    /// Require the entire trajectory in current history, with its oldest
    /// bound advancing when recording. Linear paths need endpoint checks.
    fn safe(self, capture: &Capture, recording: bool) -> Option<()> {
        let duration = self.spec?.duration;
        let (a, af) = self.coordinate(self.age)?;
        let (b, bf) = self.coordinate(duration - 1)?;
        let a_last = a.checked_add(if af > 0.0 { 1 } else { 0 })?;
        let b_last = b.checked_add(if bf > 0.0 { 1 } else { 0 })?;
        let steps = if recording {
            u64::from(duration - 1 - self.age)
        } else {
            0
        };
        let final_head = capture.head().checked_add(steps)?;
        (a_last.max(b_last) < capture.head()
            && a >= capture.oldest()
            && b >= final_head.saturating_sub(capture.capacity() as u64))
        .then_some(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveError {
    Invalid,
    History,
    Full,
}

pub struct LiveGranular {
    capture: Capture,
    grains: [Grain; MAX_GRAINS],
    hann: [f32; WINDOW_STEPS + 1],
    feedback: f32,
    previous_wet: [f32; 2],
    normalize: bool,
    cubic: bool,
    dropped: u64,
}

impl LiveGranular {
    pub fn new(capacity: usize) -> Option<Self> {
        Some(Self {
            capture: Capture::new(capacity)?,
            grains: [Grain::default(); MAX_GRAINS],
            hann: prepare_hann(),
            feedback: 0.0,
            previous_wet: [0.0; 2],
            normalize: true,
            cubic: false,
            dropped: 0,
        })
    }

    pub fn captured(&self) -> usize {
        (self.capture.head() - self.capture.oldest()) as usize
    }

    pub fn frozen(&self) -> bool {
        self.capture.frozen()
    }

    pub fn active(&self) -> usize {
        self.grains.iter().filter(|grain| grain.active).count()
    }

    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Freeze immediately; reject resume if it would invalidate a grain.
    pub fn set_frozen(&mut self, frozen: bool) -> bool {
        if !frozen
            && self.capture.frozen()
            && self
                .grains
                .iter()
                .filter(|grain| grain.active)
                .any(|grain| grain.safe(&self.capture, true).is_none())
        {
            return false;
        }
        self.capture.set_frozen(frozen);
        true
    }

    pub fn set_feedback(&mut self, feedback: f32) -> bool {
        if !(0.0..=0.95).contains(&feedback) {
            return false;
        }
        self.feedback = feedback;
        true
    }

    pub fn set_normalize(&mut self, normalize: bool) {
        self.normalize = normalize;
    }

    /// Optional cubic interpolation; linear fallback at history boundaries.
    pub fn set_cubic(&mut self, cubic: bool) {
        self.cubic = cubic;
    }

    pub fn spawn(&mut self, spec: LiveSpec) -> Result<(), LiveError> {
        if !spec.valid() {
            return Err(LiveError::Invalid);
        }
        let start = self
            .capture
            .head()
            .checked_sub(u64::from(spec.delay) + 1)
            .ok_or(LiveError::History)?;
        let grain = Grain {
            active: true,
            start,
            age: 0,
            spec: Some(spec),
        };
        grain
            .safe(&self.capture, !self.capture.frozen())
            .ok_or(LiveError::History)?;
        let Some(slot) = self.grains.iter_mut().find(|grain| !grain.active) else {
            self.dropped = self.dropped.saturating_add(1);
            return Err(LiveError::Full);
        };
        *slot = grain;
        Ok(())
    }

    /// Render wet stereo, then record input plus delayed wet feedback.
    /// No allocation. Neither interpolation mode is band-limited.
    pub fn tick(&mut self, input: [f32; 2]) -> [f32; 2] {
        let mut wet = [0.0; 2];
        let mut weight_sum = 0.0_f32;
        for grain in self.grains.iter_mut().filter(|grain| grain.active) {
            let frame = grain
                .coordinate(grain.age)
                .and_then(|(seq, frac)| {
                    if self.cubic {
                        self.capture.interpolate_cubic(seq, frac)
                    } else {
                        self.capture.interpolate(seq, frac)
                    }
                });
            let (Some([l, r]), Some(spec)) = (frame, grain.spec) else {
                grain.active = false;
                self.dropped = self.dropped.saturating_add(1);
                continue;
            };
            let phase = f64::from(grain.age) / f64::from(spec.duration - 1);
            let weight = envelope(&self.hann, spec.envelope, phase) * spec.gain;
            wet[0] += l * weight * (1.0 - spec.pan.max(0.0));
            wet[1] += r * weight * (1.0 + spec.pan.min(0.0));
            weight_sum += weight;
            grain.age += 1;
            grain.active = grain.age < spec.duration;
        }
        if self.normalize {
            wet = wet.map(|x| x / weight_sum.max(1.0));
        }
        wet = wet.map(finite_sample);
        let [l, r] = input;
        let [prev_l, prev_r] = self.previous_wet;
        self.capture.record([
            finite_sample(l).clamp(-1.0, 1.0) + prev_l * self.feedback,
            finite_sample(r).clamp(-1.0, 1.0) + prev_r * self.feedback,
        ]);
        self.previous_wet = wet;
        wet
    }
}
