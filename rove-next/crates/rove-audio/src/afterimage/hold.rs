//! Capture a recent slice in place, rather than copying on the callback.
use crate::capture::Capture;

pub struct Hold {
    capture: Capture,
    start: u64,
    length: u64,
    cursor: u64,
    fade: u64,
}

impl Hold {
    pub fn new(rate: u32) -> Option<Self> {
        Some(Self {
            capture: Capture::new(rate as usize * 2)?,
            start: 0,
            length: 0,
            cursor: 0,
            fade: u64::from(rate / 200),
        })
    }

    pub fn tick(&mut self, input: [f32; 2], held: bool, length: u64) -> [f32; 2] {
        if held && !self.capture.frozen() {
            self.length = length.min(self.capture.head() - self.capture.oldest());
            self.start = self.capture.head() - self.length;
            self.cursor = 0;
            // Do not latch an empty capture on launch.
            self.capture.set_frozen(self.length >= 4);
        } else if !held && self.capture.frozen() {
            self.capture.set_frozen(false);
        }
        if !self.capture.frozen() {
            self.capture.record(input);
            return input;
        }
        let sample = self
            .capture
            .read(self.start + self.cursor)
            .unwrap_or([0.0; 2]);
        let fade = self.fade.min(self.length / 4).max(1);
        let amplitude =
            (self.cursor.min(self.length - 1 - self.cursor) as f32 / fade as f32).min(1.0);
        self.cursor = (self.cursor + 1) % self.length;
        sample.map(|x| x * amplitude)
    }
}
