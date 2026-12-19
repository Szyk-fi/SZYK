//! Two independently owned loop layers. Epoch tags make undo bounded.
use super::parameters::*;

pub const SECONDS: usize = 60;

use rove_sdk::{PhraseAudio, PhraseState as State};

pub struct Phrase {
    base: Vec<[f32; 2]>,
    dub: Vec<[f32; 2]>,
    tags: Vec<u64>,
    epoch: u64,
    state: State,
    len: usize,
    playhead: f64,
    rate: u32,
    record_beat: usize,
    finish_at: Option<(usize, bool)>,
}

impl Phrase {
    pub fn new(rate: u32) -> Self {
        let capacity = rate as usize * SECONDS;
        Self {
            base: vec![[0.0; 2]; capacity],
            dub: vec![[0.0; 2]; capacity],
            tags: vec![0; capacity],
            epoch: 1,
            state: State::Empty,
            len: 0,
            playhead: 0.0,
            rate,
            record_beat: 1,
            finish_at: None,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn frames(&self) -> usize {
        self.len
    }

    fn invalidate_dub(&mut self) {
        // If a counter were exhausted, disable future overdubs rather than clear
        // millions of tags on the audio thread or reuse an earlier epoch.
        self.epoch = self.epoch.saturating_add(1);
    }

    /// Finish on the nearest attainable whole beat. When rounding up,
    /// keep recording the actual input until the boundary arrives.
    fn request_close(&mut self, v: &Values, stop: bool) {
        if v[QUANTIZE] >= 0.5 && self.len > 0 {
            let beat = self.record_beat;
            let nearest = ((self.len + beat / 2) / beat).max(1) * beat;
            let target = nearest.min(self.base.len() / beat * beat).max(1);
            if target > self.len {
                self.finish_at = Some((target, stop));
                return;
            }
            self.len = target;
        }
        self.close(v, stop);
    }

    fn close(&mut self, v: &Values, stop: bool) {
        self.finish_at = None;
        self.playhead = if v[LOOP_REVERSE] >= 0.5 && self.len > 0 {
            (self.len - 1) as f64
        } else {
            0.0
        };
        self.state = if self.len == 0 {
            State::Empty
        } else if stop {
            State::Stopped
        } else if v[LOOP_ORDER] >= 0.5 && v[LOOP_BURST] < 0.5 {
            State::Overdub
        } else {
            State::Playing
        };
    }

    // 0 idle, 1 start fresh, 2 play/close, 3 layer, 4 pause, 5 undo, 6 erase.
    pub fn command(&mut self, command: u8, v: &Values) {
        match command {
            1 => {
                self.invalidate_dub();
                self.finish_at = None;
                self.record_beat = beat_frames(v, self.rate).round().max(1.0) as usize;
                self.len = 0;
                self.playhead = 0.0;
                self.state = State::Recording;
            }
            2 if self.state == State::Recording => self.request_close(v, false),
            2 if self.len > 0 => self.state = State::Playing,
            3 if self.len > 0 && self.state == State::Playing && v[LOOP_BURST] < 0.5 => {
                self.state = State::Overdub;
            }
            4 if self.state == State::Recording => self.request_close(v, true),
            4 if self.len > 0 => self.state = State::Stopped,
            5 => self.invalidate_dub(),
            6 => {
                self.invalidate_dub();
                self.len = 0;
                self.state = State::Empty;
                self.finish_at = None;
                self.playhead = 0.0;
            }
            _ => {}
        }
    }

    fn frame(&self, index: usize) -> [f32; 2] {
        let base = self.base.get(index).copied().unwrap_or([0.0; 2]);
        if self.epoch == u64::MAX || self.tags.get(index) != Some(&self.epoch) {
            return base;
        }
        let dub = self.dub.get(index).copied().unwrap_or([0.0; 2]);
        [base[0] + dub[0], base[1] + dub[1]].map(|x| x.clamp(-1.0, 1.0))
    }

    pub fn export(&self) -> Option<PhraseAudio> {
        if self.state == State::Recording || self.state == State::Overdub {
            return None;
        }
        Some(PhraseAudio {
            sample_rate: self.rate,
            frames: (0..self.len).map(|i| self.frame(i)).collect(),
        })
    }

    pub fn import(&mut self, audio: &PhraseAudio, v: &Values) -> bool {
        if audio.sample_rate != self.rate
            || audio.frames.len() > self.base.len()
            || audio
                .frames
                .iter()
                .flatten()
                .any(|x| !(-1.0..=1.0).contains(x))
        {
            return false;
        }
        self.invalidate_dub();
        self.finish_at = None;
        self.len = audio.frames.len();
        self.base[..self.len].copy_from_slice(&audio.frames);
        self.close(v, true);
        true
    }

    pub fn tick(&mut self, input: [f32; 2], v: &Values) -> [f32; 2] {
        if self.state == State::Recording {
            if let Some(slot) = self.base.get_mut(self.len) {
                *slot = input;
                self.len += 1;
            }
            if let Some((target, stop)) = self.finish_at {
                if self.len >= target {
                    self.close(v, stop);
                }
            } else if self.len == self.base.len() {
                self.request_close(v, false);
            }
            return [0.0; 2];
        }
        if !matches!(self.state, State::Playing | State::Overdub) || self.len == 0 {
            return [0.0; 2];
        }
        let index = self.playhead.floor() as usize;
        let next = (index + 1) % self.len;
        let frac = (self.playhead - index as f64) as f32;
        let a = self.frame(index);
        let b = self.frame(next);
        let fade = ((self.rate as f32 * v[LOOP_FADE]) as usize)
            .min(self.len / 2)
            .max(1);
        let edge = match v[LOOP_SHAPE].round() as usize {
            1 => index,
            2 => self.len - 1 - index,
            _ => index.min(self.len - 1 - index),
        };
        let gain = (edge as f32 / fade as f32).min(1.0);
        let out = [
            (a[0] + frac * (b[0] - a[0])) * gain,
            (a[1] + frac * (b[1] - a[1])) * gain,
        ];
        let direction = if v[LOOP_REVERSE] >= 0.5 { -1.0 } else { 1.0 };
        // At non-unity speeds, cover skipped frames at fast rates and scale
        // repeated contributions at slow rates. Processing remains bounded.
        let speed = loop_speed(v);
        if self.state == State::Overdub && v[LOOP_BURST] < 0.5 && self.epoch != u64::MAX {
            let count = (speed.ceil() as usize).min(self.len);
            for offset in 0..count {
                let slot = if direction > 0.0 {
                    (index + offset) % self.len
                } else {
                    (index + self.len - offset) % self.len
                };
                if self.tags[slot] != self.epoch {
                    self.tags[slot] = self.epoch;
                    self.dub[slot] = [0.0; 2];
                }
                for (value, sample) in self.dub[slot].iter_mut().zip(input) {
                    *value = (*value + sample * speed.min(1.0)).clamp(-1.0, 1.0);
                }
            }
        }
        self.playhead =
            (self.playhead + direction * f64::from(loop_speed(v))).rem_euclid(self.len as f64);
        // Floating-point rem_euclid may round to the upper endpoint.
        if self.playhead >= self.len as f64 {
            self.playhead = 0.0;
        }
        out
    }
}
