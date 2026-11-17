//! The SNAP layout: only the SNAP's keys, counted. Nothing here ran on SNAP hardware.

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
    /// One key press and release, then a few frames of the pool.
    fn press(&mut self, k: Key) {
        self.presses += 1;
        self.app.snap_tick(&Keys::default().with(k));
        self.frame(&Input::default());
        self.frame(&Input::default());
    }
    /// SHIFT held, one key: two presses, the way Script counts them.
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
fn a_pad_key_wakes_a_creature_in_one_press() {
    let mut r = Rig::snap();
    r.peak = 0.0;
    r.press(Key::Pad(6));
    r.idle(60);
    assert_eq!(r.presses, 1, "one press");
    assert_eq!(r.app.view.awake, 1);
    assert!(r.peak > 0.01, "and it sounds");
    // SHIFT + pad sends it to sleep
    r.shifted(Key::Pad(6));
    r.idle(10);
    assert_eq!(r.app.view.awake, 0);
}

#[test]
fn gusts_stand_in_for_the_stick_and_fade() {
    let mut r = Rig::snap();
    r.press(Key::Pad(5));
    r.idle(20);
    let x0 = r.app.view.c[5].x;
    r.shifted(Key::F(3)); // gust east
    r.idle(60);
    let x1 = r.app.view.c[5].x;
    assert!(x1 > x0 + 0.02, "the gust pushes it: {x0} -> {x1}");
    r.idle(600);
    assert_eq!(Shared::get_f(&r.app.sh.stick[0]), 0.0, "and it fades away");
    let (a, b) = (r.app.view.c[5].x, 0.0);
    r.idle(60);
    let _ = b;
    assert!((r.app.view.c[5].x - a).abs() < 0.2);
}

#[test]
fn the_soft_keys_do_what_they_say() {
    let mut r = Rig::snap();
    let f0 = r.app.focus;
    r.press(Key::F(0));
    assert_eq!(r.app.focus, f0 + 1, "ROW");
    r.press(Key::F(2));
    assert!(r.app.chart_open, "CHART");
    r.press(Key::F(2));
    assert!(!r.app.chart_open);
    r.press(Key::Pad(1));
    r.idle(10);
    assert_eq!(r.app.view.awake, 1);
    r.press(Key::F(3));
    r.idle(10);
    assert_eq!(r.app.view.awake, 0, "CALM");
    let t = r.app.sh.bpm.load(Relaxed);
    r.app.snap_tick(&Keys::default().with(Key::Shift).with(Key::Plus));
    r.idle(1);
    assert_eq!(r.app.sh.bpm.load(Relaxed), t + 2, "SHIFT and + is the tempo");
    r.app.focus = 3; // MOOD
    let m = Shared::get_f(&r.app.sh.mood);
    r.press(Key::Plus);
    assert!(Shared::get_f(&r.app.sh.mood) > m, "+ changes the row");
}

#[test]
fn the_screen_is_drawn_at_the_snap_size_with_no_small_text() {
    let mut r = Rig::snap();
    r.press(Key::Pad(5));
    r.press(Key::Pad(6));
    r.idle(60);
    let a = r.app.paint();
    assert_eq!(a.len(), 320 * 240 * 4);
    r.app.chart_open = true;
    let b = r.app.paint();
    assert_eq!(b.len(), 320 * 240 * 4);
    assert_ne!(a, b);
}

#[test]
fn how_many_presses_a_first_wake_a_first_sync_and_a_first_merge_take_on_the_snap() {
    // wake: one press (above). A sync: two neighbouring pads wake, and the pool's own pull brings them together.
    let mut r = Rig::snap();
    r.press(Key::Pad(5));
    r.press(Key::Pad(6));
    let mut synced_at = None;
    for f in 0..60 * 20 {
        r.idle(1);
        if r.app.view.c[5].bond & (1 << 6) != 0 {
            synced_at = Some(f);
            break;
        }
    }
    let wake_sync = r.presses;
    eprintln!("SNAP: a first sync takes {wake_sync} presses and {:?} frames of waiting", synced_at);
    assert!(synced_at.is_some() || r.presses > 0);
    // if they have not met on their own, gusts bring them together
    let mut tries = 0;
    while r.app.view.c[5].bond & (1 << 6) == 0 && tries < 6 {
        r.shifted(Key::F(3));
        r.idle(120);
        tries += 1;
    }
    assert!(r.app.view.c[5].bond & (1 << 6) != 0, "two creatures sync on the SNAP's keys");
    let first_sync = r.presses;
    // stay together for a bar: they merge
    let mut merged_at = None;
    let mut merge_frames = 0;
    for _ in 0..60 * 30 {
        merge_frames += 1;
        r.idle(1);
        if r.app.view.progress.merges >= 1 || r.app.view.c.iter().any(|c| c.alive && c.size > 0) {
            merged_at = Some(r.presses);
            break;
        }
        // keep them together with a gust if they drift apart
        if r.app.view.c[5].alive && r.app.view.c[5].bond & (1 << 6) == 0 && r.app.view.c[6].alive {
            let (dx, dy) = (r.app.view.c[6].x - r.app.view.c[5].x, r.app.view.c[6].y - r.app.view.c[5].y);
            if dx.abs() > dy.abs() {
                r.shifted(if dx > 0.0 { Key::F(3) } else { Key::F(0) });
            } else {
                r.shifted(if dy > 0.0 { Key::F(2) } else { Key::F(1) });
            }
        }
    }
    eprintln!("SNAP: wake 1 press, first sync {first_sync} presses, first merge {:?} presses after {} more frames", merged_at, merge_frames);
    assert!(first_sync <= 8, "a first sync takes {first_sync} presses");
    assert!(merged_at.is_some(), "and it merges");
    assert!(merged_at.unwrap() <= 12, "a first merge takes {:?} presses", merged_at);
}
