//! Beat chop: four bars of the track cut on the grid into 16 one-beat
//! slices that the pads play. A pad jumps to its slice; in roll mode the
//! slice repeats while the pad is held, and in roll and slip modes the
//! track keeps running underneath, so letting go drops back exactly where
//! the music would have been (the "slip" of club decks).
use super::{Deck, Pending};

pub const SLICES: u8 = 16;

/// What a pad does, chosen by the chop mode parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChopMode {
    /// Jump to the slice and keep playing from there.
    Trigger,
    /// Repeat the slice while held, return to the running track on release.
    Roll,
    /// Play on from the slice while held, return on release.
    Slip,
}

/// Loop state saved while a roll borrows the loop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Held {
    /// The pad held (1..16), 0 for a roll from the roll pads.
    pub slice: u8,
    /// The loop is borrowed and goes back on release.
    roll: bool,
    loop_in: Option<f64>,
    loop_out: Option<f64>,
    looping: bool,
}

impl Deck {
    /// Cut the four bars that hold the head (bars counted from the grid's
    /// downbeat); false without a grid.
    pub fn chop_here(&mut self) -> bool {
        let Some(period) = self.period() else {
            return false;
        };
        let bar = 4.0 * period;
        self.chop = Some(self.anchor + ((self.position - self.anchor) / bar).floor() * bar);
        true
    }

    pub fn chop_clear(&mut self) {
        self.release_slice();
        self.chop = None;
    }

    pub fn set_chop_mode(&mut self, mode: ChopMode) {
        self.chop_mode = mode;
    }

    pub fn chop_mode(&self) -> ChopMode {
        self.chop_mode
    }

    /// Start of the chopped region in seconds.
    pub fn chop_seconds(&self) -> Option<f64> {
        let track = self.track.as_ref()?;
        self.chop.map(|c| c / f64::from(track.rate()))
    }

    /// The slice (1..16) under the head, 0 outside the region.
    pub fn slice_now(&self) -> u8 {
        match (self.chop, self.period()) {
            (Some(start), Some(period)) => {
                let s = ((self.position - start) / period).floor();
                if (0.0..f64::from(SLICES)).contains(&s) {
                    s as u8 + 1
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    /// The pad held now, 0 for none.
    pub fn slice_held(&self) -> u8 {
        self.held.map_or(0, |h| h.slice)
    }

    /// Press pad `slice` (1..16). Cuts the region first if there is none.
    pub fn press_slice(&mut self, slice: u8) -> bool {
        if !(1..=SLICES).contains(&slice) || (self.chop.is_none() && !self.chop_here()) {
            return false;
        }
        let (Some(start), Some(period)) = (self.chop, self.period()) else {
            return false;
        };
        // A second pad while one is held moves the roll, but the slip
        // point and the saved loop stay those of the first press.
        let saved = self.held.unwrap_or(Held {
            slice,
            roll: false,
            loop_in: self.loop_in,
            loop_out: self.loop_out,
            looping: self.looping,
        });
        let at = start + f64::from(slice - 1) * period;
        if self.chop_mode != ChopMode::Trigger && self.slip.is_none() {
            self.slip = Some(self.position);
        }
        if self.chop_mode == ChopMode::Roll {
            self.loop_in = Some(at);
            self.loop_out = Some(at + period);
            self.looping = true;
        }
        let roll = saved.roll || self.chop_mode == ChopMode::Roll;
        self.held = Some(Held {
            slice,
            roll,
            ..saved
        });
        if self.playing {
            self.jump(at);
        } else {
            self.position = at;
            self.play(true);
        }
        true
    }

    /// Hold a roll: repeat `beats` from the beat at or before the head
    /// while the track runs on underneath; `release_slice` lets go.
    pub fn press_roll(&mut self, beats: f64) -> bool {
        let Some(period) = self.period() else {
            return false;
        };
        if !self.playing() || !(1.0 / 32.0..=4.0).contains(&beats) {
            return false;
        }
        let saved = self.held.unwrap_or(Held {
            slice: 0,
            roll: true,
            loop_in: self.loop_in,
            loop_out: self.loop_out,
            looping: self.looping,
        });
        if self.slip.is_none() {
            self.slip = Some(self.position);
        }
        // Start on the grid at or before the head, in steps of the roll.
        let step = beats * period;
        let start = match (self.held, self.loop_in) {
            (Some(_), Some(start)) => start,
            _ => self.anchor + ((self.position - self.anchor) / step).floor() * step,
        };
        self.loop_in = Some(start);
        self.loop_out = Some(start + step);
        self.looping = true;
        self.held = Some(Held {
            slice: 0,
            roll: true,
            ..saved
        });
        if self.position >= start + step {
            self.jump(start + (self.position - start) % step);
        }
        true
    }

    /// Let go of the pad: a roll gives the loop back, and a slipping deck
    /// jumps to where the track ran on to.
    pub fn release_slice(&mut self) {
        let Some(held) = self.held.take() else { return };
        if held.roll {
            self.loop_in = held.loop_in;
            self.loop_out = held.loop_out;
            self.looping = held.looping;
        }
        if self.slip.is_some() {
            if self.playing() {
                // The jump lands when the fade-out ends, on the shadow head
                // as it is then, so the 2 ms fade costs no drift.
                self.pending = Pending::Slip;
                self.target = 0.0;
            } else if let Some(to) = self.slip.take() {
                self.position = to;
            }
        }
    }
}
