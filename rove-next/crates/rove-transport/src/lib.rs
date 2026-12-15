#![no_std]
//! Integer sample position; tempo changes preserve the current beat.
pub mod external_clock;
pub mod rhythm;
pub mod rhythm_clock;
pub mod rhythm_scene;
pub mod sequencer;
#[derive(Clone, Copy)]
pub struct Transport {
    rate: u32,
    bpm: f64,
    frame: u64,
    anchor_frame: u64,
    anchor_beat: f64,
    running: bool,
}

impl Transport {
    pub fn new(rate: u32, bpm: f64) -> Option<Self> {
        if rate == 0 || !bpm.is_finite() || !(1.0..=999.0).contains(&bpm) {
            return None;
        }
        Some(Self {
            rate,
            bpm,
            frame: 0,
            anchor_frame: 0,
            anchor_beat: 0.0,
            running: false,
        })
    }

    pub fn set_running(&mut self, running: bool) {
        self.running = running;
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }

    pub fn beat(&self) -> f64 {
        self.anchor_beat
            + (self.frame - self.anchor_frame) as f64 * self.bpm / (60.0 * f64::from(self.rate))
    }

    pub fn advance(&mut self, frames: u32) {
        if self.running {
            self.frame = self.frame.saturating_add(u64::from(frames));
        }
    }

    pub fn set_bpm(&mut self, bpm: f64) -> bool {
        if !bpm.is_finite() || !(1.0..=999.0).contains(&bpm) {
            return false;
        }
        self.anchor_beat = self.beat();
        self.anchor_frame = self.frame;
        self.bpm = bpm;
        true
    }

    pub fn reset(&mut self) {
        self.frame = 0;
        self.anchor_frame = 0;
        self.anchor_beat = 0.0;
    }
}
