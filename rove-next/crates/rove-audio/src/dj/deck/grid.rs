//! The deck's beat grid: beat position, beat loops and jumps, and the
//! phase alignment sync uses. The grid comes from the loader's analysis.
use super::{Deck, Pending};

impl Deck {
    pub fn tempo(&self) -> f64 {
        self.tempo
    }

    pub fn nudging(&self) -> bool {
        self.nudge != 0.0
    }

    pub fn set_bias(&mut self, ratio: f64) {
        self.bias = ratio.clamp(-0.05, 0.05);
    }

    /// Set the grid: `bpm` 0 clears it; the anchor is in seconds.
    pub fn set_grid(&mut self, bpm: f64, anchor_seconds: f64) {
        let Some(track) = &self.track else { return };
        self.bpm = bpm;
        self.anchor = anchor_seconds * f64::from(track.rate());
    }

    pub fn set_bpm(&mut self, bpm: f64) {
        let anchor = self.anchor_seconds();
        self.set_grid(bpm, anchor);
    }

    pub fn anchor_seconds(&self) -> f64 {
        self.track
            .as_ref()
            .map_or(0.0, |t| self.anchor / f64::from(t.rate()))
    }

    /// Beat length in track frames, when the track has a grid.
    pub(super) fn period(&self) -> Option<f64> {
        let track = self.track.as_ref()?;
        (self.bpm > 0.0).then(|| 60.0 * f64::from(track.rate()) / self.bpm)
    }

    /// The track's own BPM (at tempo 0).
    pub fn bpm(&self) -> Option<f64> {
        (self.bpm > 0.0 && self.track.is_some()).then_some(self.bpm)
    }

    /// BPM as it plays now, with tempo and nudge.
    pub fn bpm_now(&self) -> Option<f64> {
        self.bpm()
            .map(|b| b * (1.0 + self.tempo) * (1.0 + self.nudge))
    }

    /// Beats since the anchor, fractional: the grid position of the head.
    pub fn beat(&self) -> Option<f64> {
        self.period().map(|p| (self.position - self.anchor) / p)
    }

    pub(super) fn jump(&mut self, to: f64) {
        if self.playing {
            self.pending = Pending::Jump(to);
            self.target = 0.0;
        } else {
            self.position = to;
        }
    }

    /// Loop `beats` beats from the beat at or before the head; while a
    /// loop runs, resize it from its start (the loop-size buttons).
    pub fn beat_loop(&mut self, beats: f64) -> bool {
        let Some(period) = self.period() else {
            return false;
        };
        let start = match (self.looping, self.loop_in) {
            (true, Some(start)) => start,
            _ => self.anchor + ((self.position - self.anchor) / period).floor() * period,
        };
        let end = start + beats * period;
        self.loop_in = Some(start);
        self.loop_out = Some(end);
        self.looping = true;
        if self.position >= end {
            self.jump(start + (self.position - start) % (end - start));
        }
        true
    }

    pub fn loop_beats(&self) -> Option<f64> {
        match (self.looping, self.loop_in, self.loop_out, self.period()) {
            (true, Some(a), Some(b), Some(p)) => Some((b - a) / p),
            _ => None,
        }
    }

    /// Move the head by whole beats (and a running loop with it).
    pub fn beat_jump(&mut self, beats: f64) -> bool {
        let (Some(period), Some(track)) = (self.period(), &self.track) else {
            return false;
        };
        let delta = beats * period;
        let to = (self.position + delta).clamp(0.0, track.len() as f64);
        if self.looping {
            self.loop_in = self.loop_in.map(|v| v + delta);
            self.loop_out = self.loop_out.map(|v| v + delta);
        }
        self.jump(to);
        true
    }

    /// Jump to the nearest point whose beat phase is `phase` (0..1): how
    /// sync drops a deck onto the other's beat.
    pub fn align(&mut self, phase: f64) {
        let (Some(period), Some(beat)) = (self.period(), self.beat()) else {
            return;
        };
        let mut shift = phase - beat.rem_euclid(1.0);
        if shift > 0.5 {
            shift -= 1.0;
        } else if shift < -0.5 {
            shift += 1.0;
        }
        if shift.abs() * period > 8.0 {
            self.jump(self.position + shift * period);
        }
    }
}
