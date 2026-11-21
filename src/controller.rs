//! Shared state written by the MIDI listener thread (main.rs) and read
//! once per frame by `Input::poll` — this is how an external controller
//! (an Ableton Push 2 used as a grid/knob controller, in this case) feeds
//! the same `Input` the keyboard does. See main.rs for the exact note/CC
//! numbers this expects from the controller.
//!
//! `grid` is level state (mirrors Note On/Off directly, same semantics as
//! the keyboard's held-key state). `top`/`knob*_press` are latched: the
//! MIDI callback sets them true, and `Input::poll` consumes (clears) them
//! once per frame so a single press reads as exactly one edge no matter
//! how many render frames land between the Note On and the next poll.
//! `knob*_delta` accumulates encoder ticks the same way.

#[path = "push2.rs"]
pub mod push2;
#[path = "performance_routing.rs"]
pub mod performance;

use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering};

/// Ableton Push 2 note map for the region you picked (per your chart):
/// bottom-left 4x4 pads = the note grid, the row directly above = the 4
/// top buttons. Shared between MIDI input parsing (main.rs's
/// `handle_midi_message`) and LED output (`led_output.rs`/os.rs) so
/// both sides agree on which physical pad a given index means --
/// duplicating this table between "what note means pad 5" and "what
/// note lights pad 5" would drift the moment one got tuned against
/// real hardware and the other didn't.
///
/// Assumes scientific pitch notation (C4 = MIDI 60) converting your
/// chart's note names to numbers. Ableton's own UI sometimes labels
/// middle C as "C3" instead of "C4" -- if pads don't respond (or light
/// up in the wrong place), watch the "midi: unmapped note/CC" lines
/// while you press things, and shift these tables by the offset you
/// see (probably +/-12 for notes).
pub const GRID_NOTES: [u8; 16] = [
    60, 61, 62, 63, // C4 C#4 D4 D#4
    52, 53, 54, 55, // E3 F3 F#3 G3
    44, 45, 46, 47, // G#2 A2 A#2 B2
    36, 37, 38, 39, // C2 C#2 D2 D#2
];
pub const TOP_NOTES: [u8; 4] = [68, 69, 70, 71]; // G#4 A4 A#4 B4

pub struct ControllerState {
    pub push2: std::sync::Mutex<push2::Surface>,
    pub grid: [AtomicBool; 16],
    /// Pads held by a game controller (see controller_map.rs), kept apart
    /// from `grid` so a controller poll never cancels a MIDI pad press.
    pub gamepad_grid: [AtomicBool; 16],
    /// Pads held on a phone through remote play (see remote.rs). Its own
    /// array for the same reason as `gamepad_grid`: another source polling
    /// its pads must never cancel a touch.
    pub remote_grid: [AtomicBool; 16],
    /// Discrete D-pad row steps from a game controller (like the device's
    /// own D-pad, unaffected by encoder sensitivity).
    nav_delta: AtomicI32,
    top: [AtomicBool; 4],
    knob1_delta: AtomicI32,
    knob2_delta: AtomicI32,
    /// D-pad left/right from a gamepad (see `Input::nav_x`).
    nav_x: AtomicI32,
    knob1_press: AtomicBool,
    knob2_press: AtomicBool,
    home: AtomicBool,
    // --- Play surface (see `Input`'s play-surface fields). Written by the
    // gamepad and MIDI threads, read once per frame. ---
    /// Set by the UI each frame: the app on screen plays the surface
    /// itself, so MIDI notes go to `midi_keys` (not the pads) and the
    /// gamepad's stick/shoulders/triggers stop navigating.
    pub play_surface: AtomicBool,
    keyboard_target_active: AtomicBool,
    pub stick: [AtomicF32; 2],
    stick_click: AtomicBool,
    pub hands: [AtomicF32; 2],
    /// The newest zone-grid scan of each depth sensor, set by the sensor driver's ROI-scan mode (`set_zones`). `None`
    /// while the firmware only gives the single closeness number in `hands`, which is how it is today.
    zones: std::sync::Mutex<[Option<crate::zones::ZoneReading>; 2]>,
    pub shoulders: [AtomicBool; 2],
    shoulder_press: [AtomicBool; 2],
    pub midi_keys: [AtomicU8; 128],
    pub pitch_bend: AtomicF32,
    pub mod_wheel: AtomicF32,
    pub aftertouch: AtomicF32,
    /// Per-pad firmness 0..1 from whatever reports it (the pad driver on
    /// hardware; a Push 2's velocity and polyphonic aftertouch). 0 means
    /// "no data", not "light touch" -- `Input::poll` substitutes a default
    /// for a held pad that has none.
    pub pad_pressure: [AtomicF32; 16],
}

impl ControllerState {
    pub fn new() -> Self {
        Self {
            push2: std::sync::Mutex::new(push2::Surface::default()),
            grid: std::array::from_fn(|_| AtomicBool::new(false)),
            gamepad_grid: std::array::from_fn(|_| AtomicBool::new(false)),
            remote_grid: std::array::from_fn(|_| AtomicBool::new(false)),
            nav_delta: AtomicI32::new(0),
            top: std::array::from_fn(|_| AtomicBool::new(false)),
            knob1_delta: AtomicI32::new(0),
            knob2_delta: AtomicI32::new(0),
            nav_x: AtomicI32::new(0),
            knob1_press: AtomicBool::new(false),
            knob2_press: AtomicBool::new(false),
            home: AtomicBool::new(false),
            play_surface: AtomicBool::new(false),
            keyboard_target_active: AtomicBool::new(false),
            stick: std::array::from_fn(|_| AtomicF32::new(0.0)),
            stick_click: AtomicBool::new(false),
            hands: std::array::from_fn(|_| AtomicF32::new(0.0)),
            zones: std::sync::Mutex::new([None; 2]),
            shoulders: std::array::from_fn(|_| AtomicBool::new(false)),
            shoulder_press: std::array::from_fn(|_| AtomicBool::new(false)),
            midi_keys: std::array::from_fn(|_| AtomicU8::new(0)),
            pitch_bend: AtomicF32::new(0.0),
            mod_wheel: AtomicF32::new(0.0),
            aftertouch: AtomicF32::new(0.0),
            pad_pressure: std::array::from_fn(|_| AtomicF32::new(0.0)),
        }
    }

    /// The sensor driver's newest zone-grid scan for `side` (0 = left, 1 = right); `None` when that sensor stopped or is not
    /// in zone mode. The same path the simulator's sensor model uses is `Input::zones`, so an app cannot tell them apart
    /// except by `ZoneReading::source`.
    pub fn set_zones(&self, side: usize, reading: Option<crate::zones::ZoneReading>) {
        if side < 2 {
            if let Ok(mut z) = self.zones.lock() {
                z[side] = reading;
            }
        }
    }

    /// The screen owns gesture controls; a separately armed instrument can keep
    /// owning MIDI when that screen is closed.
    pub fn set_play_surface(&self, on: bool) {
        if self.play_surface.swap(on, Ordering::Relaxed) && !on && !self.keyboard_target_active.load(Ordering::Relaxed) {
            for k in &self.midi_keys {
                k.store(0, Ordering::Relaxed);
            }
            self.pitch_bend.set(0.0);
            self.aftertouch.set(0.0);
        }
    }

    /// MIDI follows the armed instrument while an effect or launcher is visible.
    pub fn set_keyboard_target_active(&self, on: bool) {
        if self.keyboard_target_active.swap(on, Ordering::Relaxed) && !on && !self.play_surface.load(Ordering::Relaxed) {
            for k in &self.midi_keys { k.store(0, Ordering::Relaxed); }
            self.pitch_bend.set(0.);
            self.aftertouch.set(0.);
        }
    }

    // Only the macOS gamepad backend has a clickable stick / shoulders.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn set_stick_click(&self) {
        self.stick_click.store(true, Ordering::Relaxed);
    }
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn set_shoulder_press(&self, side: usize) {
        self.shoulder_press[side].store(true, Ordering::Relaxed);
    }

    /// The controller's play-surface values merged with another source's
    /// (keyboard, on-screen frame): sticks/hands take whichever is
    /// pushed further, buttons OR together, edges are consumed.
    pub fn play_surface_input(&self, other: crate::app::Input) -> crate::app::Input {
        let r = Ordering::Relaxed;
        let pick = |a: f32, b: f32| if a.abs() >= b.abs() { a } else { b };
        let mut midi = other.midi_keys;
        for (k, v) in midi.0.iter_mut().enumerate() {
            *v = (*v).max(self.midi_keys[k].load(r));
        }
        crate::app::Input {
            stick: [pick(self.stick[0].get(), other.stick[0]), pick(self.stick[1].get(), other.stick[1])],
            stick_click: self.stick_click.swap(false, r) || other.stick_click,
            hands: [self.hands[0].get().max(other.hands[0]), self.hands[1].get().max(other.hands[1])],
            zones: {
                let ours = self.zones.lock().map(|z| *z).unwrap_or([None; 2]);
                [other.zones[0].or(ours[0]), other.zones[1].or(ours[1])]
            },
            shoulders: [self.shoulders[0].load(r) || other.shoulders[0], self.shoulders[1].load(r) || other.shoulders[1]],
            shoulder_press: [self.shoulder_press[0].swap(false, r) || other.shoulder_press[0], self.shoulder_press[1].swap(false, r) || other.shoulder_press[1]],
            midi_keys: midi,
            pitch_bend: pick(self.pitch_bend.get(), other.pitch_bend),
            mod_wheel: self.mod_wheel.get().max(other.mod_wheel),
            aftertouch: self.aftertouch.get().max(other.aftertouch),
            // the device's one platter, unless the caller brought a reading of its own
            platter: if other.platter.present { other.platter } else { crate::platter::Port::shared().reading() },
            ..other
        }
    }

    /// One MIDI channel message for a play-surface app: note on/off into
    /// `midi_keys`, pitch bend, mod wheel, channel aftertouch. Returns
    /// true if it was consumed (so the caller skips its pad mapping).
    pub fn play_surface_midi(&self, status: u8, d1: u8, d2: u8) -> bool {
        if !self.play_surface.load(Ordering::Relaxed) && !self.keyboard_target_active.load(Ordering::Relaxed) {
            return false;
        }
        let r = Ordering::Relaxed;
        match status & 0xF0 {
            0x90 if d2 > 0 => self.midi_keys[(d1 & 0x7F) as usize].store(d2, r),
            0x80 | 0x90 => {
                self.midi_keys[(d1 & 0x7F) as usize].store(0, r);
                if let Some(i) = GRID_NOTES.iter().position(|n| *n == d1) {
                    self.grid[i].store(false, r);
                    self.pad_pressure[i].set(0.);
                }
            }
            0xE0 => {
                let v = ((d2 as i32) << 7 | d1 as i32) - 8192;
                self.pitch_bend.set((v as f32 / 8192.0).clamp(-1.0, 1.0));
            }
            0xB0 if d1 == 1 => self.mod_wheel.set(d2 as f32 / 127.0),
            0xD0 => self.aftertouch.set(d1 as f32 / 127.0),
            _ => return false,
        }
        true
    }

    pub fn set_top(&self, i: usize) {
        self.top[i].store(true, Ordering::Relaxed);
    }
    pub fn set_home(&self) {
        self.home.store(true, Ordering::Relaxed);
    }
    pub fn take_home(&self) -> bool {
        self.home.swap(false, Ordering::Relaxed)
    }
    /// A pad held from any source: MIDI or a game controller.
    #[allow(dead_code)] // not every preview binary reads the pads
    pub fn pad_down(&self, i: usize) -> bool {
        self.grid[i].load(Ordering::Relaxed) || self.gamepad_grid[i].load(Ordering::Relaxed) || self.remote_grid[i].load(Ordering::Relaxed)
    }
    // Written only by the game-controller backends.
    #[allow(dead_code)]
    pub fn add_nav_delta(&self, delta: i32) {
        self.nav_delta.fetch_add(delta, Ordering::Relaxed);
    }
    #[allow(dead_code)]
    pub fn take_nav_delta(&self) -> i32 {
        self.nav_delta.swap(0, Ordering::Relaxed)
    }
    pub fn add_knob1_delta(&self, delta: i32) {
        self.knob1_delta.fetch_add(delta, Ordering::Relaxed);
    }
    pub fn add_knob2_delta(&self, delta: i32) {
        self.knob2_delta.fetch_add(delta, Ordering::Relaxed);
    }
    pub fn set_knob1_press(&self) {
        self.knob1_press.store(true, Ordering::Relaxed);
    }
    pub fn set_knob2_press(&self) {
        self.knob2_press.store(true, Ordering::Relaxed);
    }

    pub fn take_top(&self, i: usize) -> bool {
        self.top[i].swap(false, Ordering::Relaxed)
    }
    pub fn take_knob1_delta(&self) -> i32 {
        self.knob1_delta.swap(0, Ordering::Relaxed)
    }
    /// A D-pad left/right step: edits values (as knob 2) and turns the
    /// play view's focused dial.
    pub fn add_nav_x(&self, delta: i32) {
        self.knob2_delta.fetch_add(delta, Ordering::Relaxed);
        self.nav_x.fetch_add(delta, Ordering::Relaxed);
    }
    pub fn take_nav_x(&self) -> i32 {
        self.nav_x.swap(0, Ordering::Relaxed)
    }
    pub fn take_knob2_delta(&self) -> i32 {
        self.knob2_delta.swap(0, Ordering::Relaxed)
    }
    pub fn take_knob1_press(&self) -> bool {
        self.knob1_press.swap(false, Ordering::Relaxed)
    }
    pub fn take_knob2_press(&self) -> bool {
        self.knob2_press.swap(false, Ordering::Relaxed)
    }
}
