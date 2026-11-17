//! The SNAP layout: only the SNAP's keys, with the press counts measured. Nothing here ran on SNAP hardware.

use super::snap::*;
use super::tests::Rig;
use super::*;
use crate::snap_input::{Key, Keys, SnapApp};

impl Rig {
    fn snap() -> Rig {
        let mut r = Rig::new("snap");
        r.app.layout = SNAP;
        r
    }
    /// One key press and release, then a few frames.
    fn press(&mut self, k: Key) {
        self.presses += 1;
        self.app.snap_tick(&Keys::default().with(k));
        self.frame(&Input::default());
        self.frame(&Input::default());
    }
    /// SHIFT held, one key: two presses, the way `Script` counts them.
    fn shifted(&mut self, k: Key) {
        self.presses += 2;
        self.app.snap_tick(&Keys::default().with(Key::Shift).with(k));
        self.frame(&Input::default());
        self.frame(&Input::default());
    }
}

#[test]
fn the_snap_layout_is_keys_only_and_the_soft_keys_fit() {
    assert!(SNAP.is_snap() && !ROVE.is_snap());
    for row in KEYS {
        for name in row {
            assert!(name.chars().count() <= crate::snap_input::FKEY_CHARS, "{name}");
        }
    }
}

#[test]
fn start_a_pattern_is_one_press() {
    let mut r = Rig::snap();
    r.press(Key::Pad(0));
    r.secs(1.0);
    assert_eq!(r.presses, 1, "start a pattern: 1 press");
    assert!(r.app.transport.running());
    assert_eq!(r.app.active(), 1);
    assert!(r.peak > 0.02);
    // or PLAY on an empty orrery
    let mut q = Rig::snap();
    q.press(Key::Play);
    q.secs(1.0);
    assert_eq!(q.presses, 1);
    assert!(q.peak > 0.02);
}

#[test]
fn add_a_ring_evolve_on_and_capture_are_one_press_each() {
    let mut r = Rig::snap();
    r.press(Key::Pad(2));
    let base = r.presses;
    r.press(Key::F(1));
    assert_eq!(r.presses - base, 1, "add a ring: 1 press");
    assert_eq!(r.app.active(), 2);
    assert_eq!(r.app.ring, 1);
    let base = r.presses;
    r.press(Key::F(2));
    assert_eq!(r.presses - base, 1, "evolve on: 1 press");
    assert_eq!(r.app.sh.evolve_pct(), EVOLVE_ON);
    r.press(Key::F(2));
    assert_eq!(r.app.sh.evolve_pct(), 0, "and off again");
    let base = r.presses;
    r.press(Key::Rec);
    assert_eq!(r.presses - base, 1, "capture a moment: 1 press");
    assert!(r.app.moments[0].is_some());
    // three rings and evolving, from nothing: pad, ADD, ADD, EVOLVE = 4 presses
    let mut q = Rig::snap();
    q.press(Key::Pad(0));
    q.press(Key::F(1));
    q.press(Key::F(1));
    q.press(Key::F(2));
    assert_eq!(q.presses, 4, "a three-ring evolving orrery from nothing: 4 presses");
    assert_eq!((q.app.active(), q.app.sh.evolve_pct()), (3, EVOLVE_ON));
    eprintln!("SNAP presses: start 1, add a ring 1, evolve 1, capture 1, a three-ring evolving orrery 4");
}

#[test]
fn the_other_keys_do_what_they_say() {
    let mut r = Rig::snap();
    r.press(Key::Pad(0));
    r.press(Key::F(1));
    let ring = r.app.ring;
    r.press(Key::F(0));
    assert_eq!(r.app.ring, (ring + 1) % RINGS, "RING");
    r.press(Key::F(3));
    assert_eq!(r.app.focus, 1, "ROW");
    // pad toggles a step of the focused ring, SHIFT + pad its accent
    r.app.select_ring(0);
    let before = r.app.sh.ring(0);
    r.press(Key::Pad(3));
    assert_ne!(r.app.sh.ring(0).mask, before.mask);
    r.shifted(Key::Pad(3));
    assert_ne!(r.app.sh.ring(0).accent >> 3 & 1, before.accent >> 3 & 1);
    // lock, spin, drop
    r.shifted(Key::F(0));
    assert!(r.app.sh.ring(0).lock);
    let m = r.app.sh.ring(0).mask;
    r.shifted(Key::F(2));
    assert_eq!(r.app.sh.ring(0).mask, rotl(m, 1));
    r.app.select_ring(1);
    r.shifted(Key::F(1));
    assert!(!r.app.sh.ring(1).on, "DROP");
    // - and + change the row; SHIFT + + is the tempo; HOME + + is the volume
    r.app.focus = 2;
    let e = r.app.sh.evolve_pct();
    r.press(Key::Plus);
    assert!(r.app.sh.evolve_pct() > e);
    let t = r.app.bpm;
    r.app.snap_tick(&Keys::default().with(Key::Shift).with(Key::Plus));
    r.frame(&Input::default());
    assert_eq!(r.app.bpm, t + 1);
    // PLAY stops, REC keeps, SHIFT + REC reseeds
    r.press(Key::Play);
    r.secs(0.3);
    assert!(!r.app.transport.running());
    let s = r.app.sh.seed();
    r.shifted(Key::Rec);
    assert_ne!(r.app.sh.seed(), s);
    // MOMENT recalls
    r.press(Key::Rec);
    r.app.adjust(Row::Tempo, 5, true);
    r.shifted(Key::F(3));
    assert!(r.app.preset.is_some());
}

#[test]
fn the_screen_is_drawn_at_the_snap_size() {
    let mut r = Rig::snap();
    r.press(Key::Pad(5));
    r.press(Key::F(1));
    r.secs(1.0);
    let a = r.app.paint();
    assert_eq!(a.len(), 320 * 240 * 4);
    r.app.snap.shift = true;
    let b = r.app.paint();
    assert_ne!(a, b, "SHIFT shows the second names");
}
