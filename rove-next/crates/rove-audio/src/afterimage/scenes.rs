//! Original scene scheduling laws. No proprietary firmware or tables.
use super::parameters::*;
use crate::{grain_effect::delay_for, granular::Envelope, live_granular::LiveSpec};
use rove_dsp::stmlib::Random;

pub const NAMES: [&str; 11] = [
    "Braid",
    "Shuffle",
    "Pitch Tide",
    "Mist",
    "Orbit",
    "Cascade",
    "Scatter",
    "Cutaway",
    "Steps",
    "Lattice",
    "Refraction",
];

pub const COLORS: [&str; 4] = ["I", "II", "III", "IV"];

pub struct Scheduler {
    pub step: u32,
    phase: f32,
    env: f32,
    cooldown: u32,
    cursor: u64,
    onsets: [u64; 16],
    onset_count: usize,
    onset_next: usize,
    random: Random,
    jitter: f32,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self {
            step: 0,
            phase: 1.0,
            env: 0.0,
            cooldown: 0,
            cursor: 0,
            onsets: [0; 16],
            onset_count: 0,
            onset_next: 0,
            random: Random::new(0x4154_5249),
            jitter: 0.5,
        }
    }
}

impl Scheduler {
    pub fn trigger(&mut self, v: &Values, rate: u32, input: [f32; 2]) -> bool {
        let scene = v[SCENE].round() as usize;
        let level = input[0].abs().max(input[1].abs());
        let onset = level > 0.025 && level > self.env * 2.5 && self.cooldown == 0;
        self.env += (level - self.env) * if level > self.env { 0.07 } else { 0.002 };
        self.cooldown = self.cooldown.saturating_sub(1);
        if onset {
            self.cooldown = rate / 15;
            self.onsets[self.onset_next] = self.cursor;
            self.onset_next = (self.onset_next + 1) % self.onsets.len();
            self.onset_count = (self.onset_count + 1).min(self.onsets.len());
        }
        self.cursor = self.cursor.saturating_add(1);
        let beat = beat_frames(v, rate) * division(v);
        let density = 1.0 + v[ACTIVITY] * 5.0;
        let interval = match scene {
            0 => beat / density,
            1 => beat * 0.5,
            2 => beat / (1.0 + density),
            3 => rate as f32 * (0.13 - v[ACTIVITY] * 0.115),
            4 => rate as f32 * 0.045,
            5 => beat / (2.0 + density),
            6 => beat * (1.2 - v[ACTIVITY]) * (0.5 + self.jitter),
            7 => beat * (1.0 + 1.5 * (1.0 - v[REPEATS])),
            8 => beat / (2.0 + density),
            9 => beat / 2.0,
            _ => beat / density,
        };
        self.phase += 1.0 / interval.max(32.0);
        if self.phase >= 1.0 || (onset && matches!(scene, 5..=8)) {
            self.phase = 0.0;
            self.step = self.step.wrapping_add(1);
            self.jitter = self.random.unit();
            return true;
        }
        false
    }

    /// Choose a recent completed transient slice, not an arbitrary ring
    /// position. Only return trajectories the live-grain reader can support.
    fn onset_delay(
        &self,
        history: usize,
        duration: u32,
        speed: f64,
        variation: usize,
    ) -> Option<u32> {
        let min = delay_for(history, duration, speed, false, 0.0)?;
        let max = delay_for(history, duration, speed, false, 1.0)?;
        let span = (f64::from(duration - 1) * speed.abs()).ceil() as u64;
        let mut valid = [0; 16];
        let mut count = 0;
        for offset in 0..self.onset_count {
            let index = (self.onset_next + self.onsets.len() - 1 - offset) % self.onsets.len();
            let age = self
                .cursor
                .saturating_sub(self.onsets[index])
                .saturating_sub(2);
            let delay = if speed < 0.0 {
                age.checked_sub(span)
            } else {
                Some(age)
            };
            if let Some(delay) = delay.and_then(|d| u32::try_from(d).ok()) {
                if (min..=max).contains(&delay) {
                    valid[count] = delay;
                    count += 1;
                }
            }
        }
        if count == 0 {
            None
        } else {
            Some(valid[(self.step as usize * (variation + 1)) % count])
        }
    }

    pub fn grain(
        &mut self,
        v: &Values,
        rate: u32,
        history: usize,
        wobble: f32,
    ) -> Option<LiveSpec> {
        let scene = v[SCENE].round() as usize;
        let color = v[COLOR].round() as usize;
        let beat = beat_frames(v, rate) * division(v);
        let d = v[ACTIVITY];
        let t = v[REPEATS];
        let n = self.step as usize;
        let cycle = 1.0 - ((n % 24) as f32 / 12.0 - 1.0).abs();
        let random = self.random.unit();
        let (seconds, speed, position) = match (scene, color) {
            (0, 0) => (0.17 + 0.45 * t, [1.0, 2.0][n % 2], 0.03),
            (0, 1) => (0.17 + 0.45 * t, [1.0, 0.5][n % 2], 0.03),
            (0, 2) => (0.12 + 0.4 * t, 2.0, 0.07),
            (0, _) => (0.17 + 0.45 * t, [0.5, 1.0, 2.0, 4.0][n % 4], 0.05),
            (1, 0) => (beat / rate as f32 * (0.4 + t), 1.0, random * d * 0.45),
            (1, 1) => (beat / rate as f32 * (0.6 + t), [1.0, 0.5][n % 2], 0.05),
            (1, 2) => (0.2 + t * 0.3, 1.0, cycle * d * 0.2),
            (1, _) => (0.06 + t * 0.25, [1.0, 0.5, 1.0][n % 3], random * d * 0.5),
            (2, 0) => (0.1 + t * 0.24, 0.5 + 0.5 * cycle, 0.08),
            (2, 1) => (0.1 + t * 0.24, 0.5 + 1.5 * cycle, 0.08),
            (2, 2) => (0.1 + t * 0.24, 1.0 + cycle, 0.08),
            (2, _) => (
                0.1 + t * 0.24,
                0.5 + 1.5
                    * if n.is_multiple_of(2) {
                        cycle
                    } else {
                        1.0 - cycle
                    },
                0.08,
            ),
            (3, 0) => (0.08 + t * 0.28, 1.0, 0.04),
            (3, 1) => (0.04 + t * 0.32, 0.96 + random * 0.08, random * d),
            (3, 2) => (0.04 + t * 0.32, [1.0, 2.0][n % 2], random * d),
            (3, _) => (0.04 + t * 0.32, [1.0, 0.5][n % 2], random * d),
            (4, 0) => (0.04 + (0.05 + t * 0.25) * cycle, 1.0, 0.025),
            (4, 1) => (0.07 + t * 0.25, 0.5, 0.025),
            (4, 2) => (0.07 + t * 0.25, 1.0, 0.025),
            (4, _) => (0.035 + t * 0.3 * self.env.clamp(0.0, 1.0), 1.0, 0.025),
            (5, 0) => (0.05 + t * 0.2, 1.0, 0.015),
            (5, 1) => (0.1 + t * 0.25, 0.99 + random * 0.02, 0.02),
            (5, 2) => (0.05 + t * 0.2, 1.0, 0.015 + 0.03 * (n % 8) as f32),
            (5, _) => (
                0.05 + t * 0.2,
                [1.0, 2.0][n % 2],
                0.015 + 0.03 * (n % 8) as f32,
            ),
            (6, 0) => (0.025 + t * 0.18, 1.0, random * d),
            (6, 1) => (0.025 + t * 0.18, [1.0, 0.5, 1.25, 2.0][n % 4], random * d),
            (6, 2) => (0.1 + t * 0.24, 1.0, random * d),
            (6, _) => (0.025 + t * 0.18, [1.0, 0.5, 1.5, 2.0][n % 4], random * d),
            (7, 0) => (0.02 + t * 0.14, 1.0, random * d * 0.6),
            (7, 1) => (0.02 + t * 0.14, 0.5 + random * 1.5, 0.07 + random * d * 0.6),
            (7, 2) => (0.05 + t * 0.2, 1.0, 0.07 + random * d * 0.6),
            (7, _) => (0.02 + t * 0.14, 0.5 + random * 2.0, random * d),
            (8, color) => {
                let steps = 2 + (5.0 * d).round() as usize;
                let ratio = if color == 0 || color == 2 {
                    1.0
                } else {
                    [1.0, 1.25, 1.5, 1.875, 2.0, 1.5, 1.25][n % steps]
                };
                (0.07 + t * 0.13, ratio, 0.04 + 0.015 * (n % steps) as f32)
            }
            (9, _) => (0.16 + 0.3 * t, 1.0, 0.04),
            (_, 0) => (0.13 + 0.5 * t, 1.0, 0.15 + 0.04 * (n % 4) as f32),
            (_, 1) => (0.13 + 0.5 * t, 1.0, 0.15),
            (_, 2) => (0.13 + 0.5 * t, [0.75, 1.0, 1.5, 2.0][n % 4], 0.15),
            (_, _) => (0.13 + 0.5 * t, [1.0, 2.0][n % 2], 0.15),
        };
        let speed = f64::from((speed * (1.0 + wobble * v[MOD_DEPTH] * 0.12)).clamp(0.125, 4.0))
            * if v[REVERSE] >= 0.5 { -1.0 } else { 1.0 };
        let contour = if v[SHAPE] >= 0.75 { 0.5 } else { 1.0 };
        let duration = (rate as f32 * (seconds * contour).clamp(0.015, 0.6)) as u32;
        let pos = position.clamp(0.0, 1.0);
        let delay = if matches!(scene, 5..=8) {
            self.onset_delay(history, duration, speed, color)
                .or_else(|| delay_for(history, duration, speed, false, pos))?
        } else {
            delay_for(history, duration, speed, false, pos)?
        };
        Some(LiveSpec {
            delay,
            duration,
            speed,
            gain: 0.65,
            pan: (self.random.unit() * 2.0 - 1.0) * v[SPREAD],
            envelope: if v[SHAPE] < 0.25 {
                Envelope::Triangle
            } else if v[SHAPE] < 0.5 {
                Envelope::Hann
            } else {
                Envelope::Parabolic
            },
        })
    }
}
