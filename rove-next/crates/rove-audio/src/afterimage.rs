//! Afterimage: original live granular/looping effect, using prepared ROVE DSP.
mod hold;
mod parameters;
mod phrase;
mod post;
mod scenes;

pub use parameters::*;
pub use rove_sdk::PhraseState;
pub use scenes::{COLORS, NAMES};

use crate::{capture::Capture, live_granular::LiveGranular};
use hold::Hold;
use phrase::Phrase;
use post::Post;
use rove_dsp::{finite_sample, Ramp};
use rove_sdk::{AudioConfig, PhraseAudio, PrepareError, Processor};
use scenes::Scheduler;

const HISTORY_SECONDS: usize = 4;
const TAP_SECONDS: usize = 13;

fn tap_capacity(rate: u32) -> usize {
    (rate as usize * TAP_SECONDS).min(crate::sample::MAX_SAMPLE_FRAMES)
}

pub fn buffer_bytes(rate: u32) -> u64 {
    u64::from(rate) * ((HISTORY_SECONDS + 2) * 8 + phrase::SECONDS * 24) as u64
        + tap_capacity(rate) as u64 * 8
        + u64::from(rate / 10) * 8
        + 4 * crate::reverb::buffer_bytes(rate)
        + crate::diffusion::buffer_bytes(rate)
        + std::mem::size_of::<Afterimage>() as u64
}

struct Prepared {
    rate: u32,
    grains: LiveGranular,
    tap_history: Capture,
    hold: Hold,
    phrase: Phrase,
    post: Post,
    scheduler: Scheduler,
    phase: f32,
    mix: Ramp,
    effect_level: Ramp,
    loop_level: Ramp,
    feedback: Ramp,
}

fn blend(a: [f32; 2], b: [f32; 2], gain: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * gain, a[1] + (b[1] - a[1]) * gain]
}

fn add(a: [f32; 2], b: [f32; 2], gain: f32) -> [f32; 2] {
    [a[0] + b[0] * gain, a[1] + b[1] * gain].map(|s| s.clamp(-1.0, 1.0))
}

impl Prepared {
    fn new(config: AudioConfig, v: &Values) -> Result<Self, PrepareError> {
        let rate = config.sample_rate;
        let mut grains = LiveGranular::new(rate as usize * HISTORY_SECONDS)
            .ok_or(PrepareError::InvalidConfig)?;
        grains.set_cubic(true);
        Ok(Self {
            rate,
            grains,
            tap_history: Capture::new(tap_capacity(rate)).ok_or(PrepareError::InvalidConfig)?,
            hold: Hold::new(rate).ok_or(PrepareError::InvalidConfig)?,
            phrase: Phrase::new(rate),
            post: Post::new(config, v)?,
            scheduler: Scheduler::default(),
            phase: 0.0,
            mix: Ramp::new(v[MIX]),
            effect_level: Ramp::new(v[EFFECT_LEVEL]),
            loop_level: Ramp::new(v[LOOP_LEVEL]),
            feedback: Ramp::new(v[REPEATS] * 0.72),
        })
    }

    fn read_tap(&self, delay: f32) -> [f32; 2] {
        let whole = delay.ceil() as u64;
        let fraction = whole as f32 - delay;
        self.tap_history
            .head()
            .checked_sub(whole)
            .and_then(|sequence| self.tap_history.interpolate(sequence, fraction))
            .unwrap_or([0.0; 2])
    }

    fn reverse_tap(&self, delay: f32, beat: f32) -> [f32; 2] {
        // Two half-overlapped backwards read windows. A moving delay of
        // 2 samples per frame reads the capture backwards at unity speed.
        let window = (beat * 0.25)
            .clamp(self.rate as f32 * 0.02, self.rate as f32 * 0.2) as u64;
        let max_delay = (self.tap_history.capacity() - 2) as f32;
        let base = delay.min(max_delay - 2.0 * window as f32).max(2.0);
        let mut output = [0.0; 2];
        for shift in [0, window / 2] {
            let offset = (self.tap_history.head() % window + shift) % window;
            let phase = offset as f32 / window as f32;
            let gain = 1.0 - (2.0 * phase - 1.0).abs();
            let frame = self.read_tap(base + 2.0 * offset as f32);
            output[0] += frame[0] * gain;
            output[1] += frame[1] * gain;
        }
        output
    }

    fn taps(&mut self, input: [f32; 2], v: &Values, wobble: f32, feedback: f32) -> [f32; 2] {
        let color = v[COLOR].round() as usize;
        // Independent, deliberately asymmetric rhythmic tap sets.
        let offsets = [
            [0.5, 1.0, 1.5, 2.0],
            [0.25, 0.75, 1.25, 1.75],
            [0.333, 0.666, 1.333, 2.0],
            [0.375, 0.875, 1.125, 1.875],
        ][color];
        let count = 1 + (3.0 * v[ACTIVITY]).round() as usize;
        let beat = beat_frames(v, self.rate) * division(v);
        let mut output = [0.0; 2];
        for (i, offset) in offsets.iter().take(count).enumerate() {
            let delay = (beat * offset * (1.0 + 0.012 * wobble * v[MOD_DEPTH]))
                .clamp(2.0, (self.tap_history.capacity() - 2) as f32);
            let frame = if v[REVERSE] >= 0.5 {
                self.reverse_tap(delay, beat)
            } else {
                self.read_tap(delay)
            };
            let gain = (1.0 - i as f32 * 0.12) / count as f32;
            let pan = if i.is_multiple_of(2) {
                -v[SPREAD]
            } else {
                v[SPREAD]
            };
            output[0] += frame[0] * gain * (1.0 - pan.max(0.0));
            output[1] += frame[1] * gain * (1.0 + pan.min(0.0));
        }
        self.tap_history.record(add(input, output, feedback));
        output
    }

    fn wet(&mut self, input: [f32; 2], v: &Values, accept: bool) -> [f32; 2] {
        let scene = v[SCENE].round() as usize;
        self.phase = (self.phase + v[MOD_RATE] / self.rate as f32).fract();
        let wobble = 1.0 - 4.0 * (self.phase - 0.5).abs();
        let feedback = self.feedback.tick();
        let grain_mode = scene != 9;
        if self.scheduler.trigger(v, self.rate, input)
            && grain_mode
            && accept
            && self.grains.active() < 24
        {
            if let Some(spec) = self
                .scheduler
                .grain(v, self.rate, self.grains.captured(), wobble)
            {
                let _ = self.grains.spawn(spec);
            }
        }
        self.grains
            .set_feedback(if accept { feedback } else { 0.0 });
        let grains = self.grains.tick(input);
        let taps = self.taps(input, v, wobble, feedback);
        let wet = if scene == 9 {
            taps
        } else if scene == 10 {
            blend(grains, taps, 0.45)
        } else {
            grains
        };
        self.post.tick(wet, v)
    }

    fn tick(&mut self, input: [f32; 2], v: &Values) -> [f32; 2] {
        let bypass = v[BYPASS] >= 0.5;
        let loop_enabled = v[LOOP_ENABLE] >= 0.5;
        let dry = input.map(|s| finite_sample(s).clamp(-1.0, 1.0));
        let capture_input = if bypass { [0.0; 2] } else { dry };
        let held = self.hold.tick(
            capture_input,
            v[HOLD] >= 0.5 && !loop_enabled && !bypass,
            (beat_frames(v, self.rate) * division(v)) as u64,
        );
        let pre = v[LOOP_PRE] >= 0.5;
        let level = self.loop_level.tick();
        let mut source = held;
        if pre && loop_enabled && !bypass {
            source = add(source, self.phrase.tick(dry, v), level);
        }
        if bypass {
            source = [0.0; 2];
        }
        let wet = self.wet(source, v, !bypass);
        let mix = self.mix.tick();
        let level_fx = self.effect_level.tick();
        let wet = wet.map(|s| (s * level_fx).clamp(-1.0, 1.0));
        let output = if bypass {
            if v[TRAILS] >= 0.5 {
                add(dry, wet, mix)
            } else {
                dry
            }
        } else if v[LOOP_ONLY] >= 0.5 {
            if pre && loop_enabled {
                source
            } else {
                dry
            }
        } else {
            // In pre mode the raw loop also reaches the dry leg.
            let dry_source = if pre && loop_enabled { source } else { dry };
            blend(dry_source, wet, mix)
        };
        if !pre && loop_enabled && !bypass {
            add(output, self.phrase.tick(output, v), level)
        } else {
            output
        }
    }

    fn update(&mut self, id: usize, previous: f32, v: &Values) {
        let frames = self.rate / 100;
        let value = v[id];
        match id {
            MIX => {
                self.mix.set(value, frames);
            }
            EFFECT_LEVEL => {
                self.effect_level.set(value, frames);
            }
            LOOP_LEVEL => {
                self.loop_level.set(value, frames);
            }
            REPEATS => {
                self.feedback.set(value * 0.72, frames);
            }
            LOOP_COMMAND if value.round() != previous.round() && v[LOOP_ENABLE] >= 0.5 => {
                self.phrase.command(value.round() as u8, v);
            }
            _ => self.post.update(id, value),
        }
    }
}

pub struct Afterimage {
    values: Values,
    prepared: Option<Prepared>,
}

impl Default for Afterimage {
    fn default() -> Self {
        Self {
            values: defaults(),
            prepared: None,
        }
    }
}

impl Afterimage {
    pub fn phrase_state(&self) -> PhraseState {
        self.prepared
            .as_ref()
            .map_or(PhraseState::Empty, |p| p.phrase.state())
    }

    pub fn phrase_frames(&self) -> usize {
        self.prepared.as_ref().map_or(0, |p| p.phrase.frames())
    }
}

impl Processor for Afterimage {
    fn phrase_status(&self) -> Option<(PhraseState, usize)> {
        self.prepared
            .as_ref()
            .map(|p| (p.phrase.state(), p.phrase.frames()))
    }

    fn export_phrase(&self) -> Option<PhraseAudio> {
        self.prepared.as_ref()?.phrase.export()
    }

    fn import_phrase(&mut self, audio: &PhraseAudio) -> bool {
        self.prepared
            .as_mut()
            .is_some_and(|p| p.phrase.import(audio, &self.values))
    }

    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.prepared = Some(Prepared::new(config, &self.values)?);
        // Loading a preset must never replay a stale record/erase command.
        self.values[LOOP_COMMAND] = 0.0;
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(prepared) = &mut self.prepared else {
            return;
        };
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            [*l, *r] = prepared.tick([*l, *r], &self.values);
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let id = id as usize;
        let Some(&(min, max, _)) = BOUNDS.get(id) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        let previous = self.values[id];
        self.values[id] = value;
        if let Some(prepared) = &mut self.prepared {
            prepared.update(id, previous, &self.values);
        }
        true
    }
}
