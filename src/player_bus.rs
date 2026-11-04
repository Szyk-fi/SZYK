//! What the player's hands are doing right now, for the Pads node.
//!
//! The shell publishes the frame's raw input here once per UI frame, before
//! the performance routing decides which app gets the pads; the Pads node's
//! audio-thread processor reads it with plain atomic loads (no locks, no
//! allocation). Nothing else writes it. It is a snapshot of the controls,
//! not a second input path: apps still get their pads and keys through
//! `Input` exactly as before.

use crate::app::Input;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicU8, Ordering};

pub struct PlayerBus {
    /// Velocity 1..=127 while the pad is held, 0 when up.
    pads: [AtomicU8; 16],
    /// Held MIDI notes (MIDI in, the computer keyboard) by velocity, 0 = up.
    keys: [AtomicU8; 128],
    /// Joystick -1..1 (+x right, +y up).
    stick: [AtomicF32; 2],
    /// Depth sensors 0..1 (0 = no hand, 1 = close).
    hands: [AtomicF32; 2],
}

impl PlayerBus {
    pub fn new() -> Self {
        Self {
            pads: std::array::from_fn(|_| AtomicU8::new(0)),
            keys: std::array::from_fn(|_| AtomicU8::new(0)),
            stick: std::array::from_fn(|_| AtomicF32::new(0.0)),
            hands: std::array::from_fn(|_| AtomicF32::new(0.0)),
        }
    }

    /// The UI thread, once per frame: the controls as they are now.
    #[allow(dead_code)] // the Slint shell and `Os::run` publish; the tests do too
    pub fn publish(&self, input: &Input) {
        let r = Ordering::Relaxed;
        for i in 0..16 {
            let v = if input.grid[i] { ((input.pad_pressure[i] * 127.0).round() as i32).clamp(1, 127) as u8 } else { 0 };
            self.pads[i].store(v, r);
        }
        for (slot, v) in self.keys.iter().zip(input.midi_keys.0.iter()) {
            slot.store(*v, r);
        }
        for i in 0..2 {
            self.stick[i].set(input.stick[i].clamp(-1.0, 1.0));
            self.hands[i].set(input.hands[i].clamp(0.0, 1.0));
        }
    }

    pub fn pad(&self, i: usize) -> u8 {
        self.pads.get(i).map_or(0, |p| p.load(Ordering::Relaxed))
    }
    pub fn key(&self, note: usize) -> u8 {
        self.keys.get(note).map_or(0, |k| k.load(Ordering::Relaxed))
    }
    pub fn stick(&self, axis: usize) -> f32 {
        self.stick.get(axis).map_or(0.0, |s| s.get())
    }
    pub fn hand(&self, side: usize) -> f32 {
        self.hands.get(side).map_or(0.0, |s| s.get())
    }
}

impl Default for PlayerBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_controls_are_what_the_bus_reads_back() {
        let bus = PlayerBus::new();
        let mut input = Input::default();
        input.grid[5] = true;
        input.pad_pressure[5] = 0.5;
        input.midi_keys.0[64] = 90;
        input.stick = [0.25, -2.0];
        input.hands = [0.8, 0.1];
        bus.publish(&input);
        assert_eq!(bus.pad(5), 64);
        assert_eq!(bus.pad(4), 0);
        assert_eq!(bus.key(64), 90);
        assert_eq!((bus.stick(0), bus.stick(1)), (0.25, -1.0));
        assert_eq!((bus.hand(0), bus.hand(1)), (0.8, 0.1));
        bus.publish(&Input::default());
        assert_eq!((bus.pad(5), bus.key(64), bus.hand(0)), (0, 0, 0.0));
    }
}
