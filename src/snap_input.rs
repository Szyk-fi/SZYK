//! The SNAP's key set, and the one place that turns it into what the two studio apps (Cairn, Runnel) do.
//!
//! The SNAP is the Rove's pocket sibling: a 2.4 inch 320 x 240 screen with no touch, no stick, no D-pad and no knobs.
//! Its keys are sixteen pads (4 x 4), `-` and `+`, four soft keys F1 to F4 (named on screen, along the bottom), HOME,
//! SHIFT, PLAY and REC. Nothing else. Everything an app does on it must be possible with these.
//!
//! `Keys` is the held state of those keys in one tick. `Mapper` turns a run of `Keys` into `Action`s: edges, SHIFT
//! chords, auto-repeat of `-` / `+` and the soft keys, HOME tap / hold. The apps only see `Action`s, so the two apps
//! cannot disagree about what a chord means. `Keys::from_input` is how the simulator feeds it: the sim's shell has no
//! SNAP keys, so a few of its inputs stand in (see `from_input`); on the device a driver would fill `Keys` directly.
//! Nothing here has run on SNAP hardware.
//!
//! The chords (the same in both apps):
//!
//! | Keys | Action |
//! |---|---|
//! | pad | `Pad` (a note, a step, an item: the view says) |
//! | SHIFT + pad | `Pad` with `shift` (the view's second meaning, drawn as a legend while SHIFT is held) |
//! | F1 to F4 | `Soft` (labelled on screen); SHIFT + F1 to F4 is the second row of labels |
//! | `-` / `+` | `Value` down / up (held: repeats) |
//! | SHIFT + `-` / `+` | `Value` with `shift` (the view says: tempo, track, bigger steps) |
//! | PLAY, SHIFT + PLAY | `Play`, `Mute` |
//! | REC, SHIFT + REC | `Rec`, `Act` (the view's main action) |
//! | HOME (tap), SHIFT + HOME | `NextView`, `PrevView` |
//! | HOME (hold) | `OpenDeck` (the OS shows the app browser; apps ignore it) |
//! | HOME + `-` / `+` | `Volume` down / up |
//!
//! No allocation: `Mapper::feed` fills a fixed array.

use crate::app::Input;

/// The SNAP screen, in the units the apps draw in (pixels).
pub const W: f32 = 320.0;
pub const H: f32 = 240.0;
/// No text on any screen is smaller than this, and a monospace character at this size is `CHAR_W` wide.
pub const TEXT: f32 = 14.0;
pub const CHAR_W: f32 = TEXT * 0.6;
/// The strip of four soft-key labels along the bottom: four cells across the screen.
pub const FKEYS: usize = 4;
pub const FKEY_W: f32 = W / FKEYS as f32;
pub const FKEY_H: f32 = 20.0;
pub const FKEY_Y: f32 = H - FKEY_H;
/// The most characters a soft-key label can have and still sit inside its cell (two pixels of margin each side).
pub const FKEY_CHARS: usize = ((FKEY_W - 4.0) / CHAR_W) as usize;

/// Characters that fit across the screen at 14 px.
pub const LINE_CHARS: usize = (W / CHAR_W) as usize;

/// The first `n` characters of `s`.
pub fn fit(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Cuts a sentence into two lines of at most `LINE_CHARS` at word breaks; whatever does not fit is dropped.
pub fn wrap2(s: &str) -> (String, String) {
    let mut lines = [String::new(), String::new()];
    let mut at = 0;
    for w in s.split_whitespace() {
        let w: String = fit(w, LINE_CHARS);
        let sep = if lines[at].is_empty() { 0 } else { 1 };
        if lines[at].chars().count() + sep + w.chars().count() > LINE_CHARS {
            if at == 1 {
                break;
            }
            at = 1;
        }
        if !lines[at].is_empty() {
            lines[at].push(' ');
        }
        lines[at].push_str(&w);
    }
    let [a, b] = lines;
    (a, b)
}

/// Ticks (at the shell's 60 per second) a key is held before it repeats, and between repeats.
pub const REPEAT_DELAY: u32 = 24;
pub const REPEAT_EVERY: u32 = 4;
/// Ticks HOME is held before it is a hold (the app browser) and no longer a tap.
pub const HOME_HOLD: u32 = 36;

/// How a screen is drawn: its size, how many tracks side by side, the height of a grid row, and whether touch exists.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub name: &'static str,
    pub w: f32,
    pub h: f32,
    /// Tracks drawn side by side.
    pub tracks_shown: usize,
    pub row_h: f32,
    pub touch: bool,
}

impl Layout {
    /// A layout with no touch is the SNAP's: the apps then take their keys from `Keys`, not from the Rove's controls.
    pub fn is_snap(&self) -> bool {
        !self.touch
    }
}

/// One key of the SNAP, for scripts and tests. `Pad` is a grid index (row-major, row 0 on top, see `pad_order`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Pad(u8),
    F(u8),
    Minus,
    Plus,
    Home,
    Shift,
    Play,
    Rec,
}

/// The held state of the SNAP's keys in one tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Keys {
    pub pads: [bool; 16],
    pub f: [bool; 4],
    pub minus: bool,
    pub plus: bool,
    pub shift: bool,
    pub home: bool,
    pub play: bool,
    pub rec: bool,
}

impl Keys {
    pub fn with(mut self, k: Key) -> Keys {
        match k {
            Key::Pad(i) => self.pads[(i as usize).min(15)] = true,
            Key::F(i) => self.f[(i as usize).min(3)] = true,
            Key::Minus => self.minus = true,
            Key::Plus => self.plus = true,
            Key::Home => self.home = true,
            Key::Shift => self.shift = true,
            Key::Play => self.play = true,
            Key::Rec => self.rec = true,
        }
        self
    }

    /// The simulator's stand-ins for the SNAP's keys (the shell has none of its own): the pads are the pad grid, F1 to
    /// F4 the four keys above it (`top`), `-` / `+` the first control's steps (`knob1`, which the shell also raises for
    /// the arrow keys), SHIFT is L1, HOME is R1, PLAY is a press of the first control or SELECT, REC a press of the
    /// second control. A step of `knob1` lasts one tick, so it never repeats on its own.
    pub fn from_input(i: &Input) -> Keys {
        Keys {
            pads: i.grid,
            f: i.top,
            minus: i.knob1 < 0,
            plus: i.knob1 > 0,
            shift: i.shoulders[0],
            home: i.shoulders[1],
            play: i.knob1_press || i.nav_select,
            rec: i.knob2_press,
        }
    }

    /// True when no key is down.
    pub fn is_idle(&self) -> bool {
        *self == Keys::default()
    }
}

/// What the keys mean to an app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// A pad went down (grid index). `shift`: SHIFT was held.
    Pad { pad: u8, shift: bool },
    /// A soft key went down (0 to 3 for F1 to F4), or repeated while held.
    Soft { key: u8, shift: bool, repeat: bool },
    /// `-` (d = -1) or `+` (d = +1), or a repeat of it.
    Value { d: i32, shift: bool },
    Play,
    Rec,
    /// SHIFT + PLAY.
    Mute,
    /// SHIFT + REC: the view's main action.
    Act,
    NextView,
    PrevView,
    /// HOME held: the OS opens the app browser. Apps ignore it.
    OpenDeck,
    /// HOME + `-` / `+`.
    Volume(i32),
}

/// The most actions one tick can produce: sixteen pads and all the rest.
pub const MAX_ACTIONS: usize = 24;

/// The actions of one tick, in a fixed array.
#[derive(Clone, Copy)]
pub struct Out {
    buf: [Action; MAX_ACTIONS],
    n: usize,
}

impl Default for Out {
    fn default() -> Out {
        Out { buf: [Action::Play; MAX_ACTIONS], n: 0 }
    }
}

impl Out {
    fn push(&mut self, a: Action) {
        if self.n < MAX_ACTIONS {
            self.buf[self.n] = a;
            self.n += 1;
        }
    }
    pub fn as_slice(&self) -> &[Action] {
        &self.buf[..self.n]
    }
    pub fn len(&self) -> usize {
        self.n
    }
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
}

/// Turns `Keys` into `Action`s. One per app.
#[derive(Clone, Copy, Default)]
pub struct Mapper {
    prev: Keys,
    /// Ticks each repeating key has been held: `-`, `+`, F1 to F4.
    held_minus: u32,
    held_plus: u32,
    held_f: [u32; 4],
    home_ticks: u32,
    /// HOME was used for something else (a chord, a hold): its release is no tap.
    home_used: bool,
}

fn repeats(held: u32) -> bool {
    held >= REPEAT_DELAY && (held - REPEAT_DELAY) % REPEAT_EVERY == 0
}

impl Mapper {
    pub fn new() -> Mapper {
        Mapper::default()
    }

    /// Forget what was held (an app was left, or a view changed under a held key).
    pub fn reset(&mut self) {
        *self = Mapper::default();
    }

    /// Takes this tick's held keys and returns what happened.
    pub fn feed(&mut self, k: &Keys) -> Out {
        let mut out = Out::default();
        let p = self.prev;
        let shift = k.shift;
        // HOME first: a chord with HOME is volume, not a tap.
        if k.home && !p.home {
            self.home_ticks = 0;
            self.home_used = false;
            if shift {
                out.push(Action::PrevView);
                self.home_used = true;
            }
        } else if k.home {
            self.home_ticks += 1;
            if self.home_ticks == HOME_HOLD && !self.home_used {
                out.push(Action::OpenDeck);
                self.home_used = true;
            }
        }
        // `-` and `+`
        for (down, was, held, d) in [(k.minus, p.minus, &mut self.held_minus, -1), (k.plus, p.plus, &mut self.held_plus, 1)] {
            if down {
                *held = if was { *held + 1 } else { 0 };
                if !was || repeats(*held) {
                    if k.home {
                        out.push(Action::Volume(d));
                        self.home_used = true;
                    } else {
                        out.push(Action::Value { d, shift });
                    }
                }
            } else {
                *held = 0;
            }
        }
        for i in 0..4 {
            if k.f[i] {
                self.held_f[i] = if p.f[i] { self.held_f[i] + 1 } else { 0 };
                let repeat = p.f[i];
                if !p.f[i] || repeats(self.held_f[i]) {
                    out.push(Action::Soft { key: i as u8, shift, repeat });
                    if k.home {
                        self.home_used = true;
                    }
                }
            } else {
                self.held_f[i] = 0;
            }
        }
        for i in 0..16 {
            if k.pads[i] && !p.pads[i] {
                out.push(Action::Pad { pad: i as u8, shift });
                if k.home {
                    self.home_used = true;
                }
            }
        }
        if k.play && !p.play {
            out.push(if shift { Action::Mute } else { Action::Play });
            if k.home {
                self.home_used = true;
            }
        }
        if k.rec && !p.rec {
            out.push(if shift { Action::Act } else { Action::Rec });
            if k.home {
                self.home_used = true;
            }
        }
        if !k.home && p.home && !self.home_used {
            out.push(Action::NextView);
        }
        self.prev = *k;
        out
    }
}

/// An app that takes the SNAP's keys. The simulator and the tests drive it through this.
pub trait SnapApp {
    /// One tick of the keys.
    fn snap_tick(&mut self, keys: &Keys);
}

/// Drives an app with key presses the way a thumb would, and counts them: a press is one key going down (SHIFT held
/// across several keys counts once). Used by the tests that measure how many presses an edit takes.
pub struct Script<'a, A: SnapApp> {
    pub app: &'a mut A,
    pub presses: u32,
    shift: bool,
}

impl<'a, A: SnapApp> Script<'a, A> {
    pub fn new(app: &'a mut A) -> Script<'a, A> {
        Script { app, presses: 0, shift: false }
    }

    fn held(&self) -> Keys {
        Keys { shift: self.shift, ..Keys::default() }
    }

    /// Press and release one key.
    pub fn tap(&mut self, k: Key) {
        if k == Key::Shift {
            // a bare SHIFT tap: counted, nothing else
            self.app.snap_tick(&Keys::default().with(Key::Shift));
            self.app.snap_tick(&Keys::default());
            self.presses += 1;
            return;
        }
        self.presses += 1;
        let down = self.held().with(k);
        self.app.snap_tick(&down);
        self.app.snap_tick(&self.held());
    }

    /// Hold SHIFT (one press), tap each key in turn, let go.
    pub fn shifted(&mut self, keys: &[Key]) {
        self.presses += 1;
        self.shift = true;
        self.app.snap_tick(&self.held());
        for k in keys {
            self.tap(*k);
        }
        self.shift = false;
        self.app.snap_tick(&Keys::default());
    }

    /// One key with SHIFT: two presses.
    pub fn chord(&mut self, k: Key) {
        self.shifted(&[k]);
    }

    /// Hold HOME and tap `k` (volume): two presses.
    pub fn home_and(&mut self, k: Key) {
        self.presses += 2;
        let h = Keys::default().with(Key::Home);
        self.app.snap_tick(&h);
        self.app.snap_tick(&h.with(k));
        self.app.snap_tick(&h);
        self.app.snap_tick(&Keys::default());
    }

    /// A key held for `ticks` ticks (one press): `-` and `+` and the soft keys repeat.
    pub fn hold(&mut self, k: Key, ticks: u32) {
        self.presses += 1;
        let down = self.held().with(k);
        for _ in 0..ticks {
            self.app.snap_tick(&down);
        }
        self.app.snap_tick(&Keys::default());
    }

    /// Several taps of one key.
    pub fn times(&mut self, k: Key, n: u32) {
        for _ in 0..n {
            self.tap(k);
        }
    }
}

/// Soft-key label cell `i` (0 to 3) on the SNAP screen: x, y, w, h.
pub fn fkey_cell(i: usize) -> (f32, f32, f32, f32) {
    (i as f32 * FKEY_W + 1.0, FKEY_Y, FKEY_W - 2.0, FKEY_H)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(m: &mut Mapper, ticks: &[Keys]) -> Vec<Action> {
        ticks.iter().flat_map(|k| m.feed(k).as_slice().to_vec()).collect()
    }

    fn k() -> Keys {
        Keys::default()
    }

    #[test]
    fn a_label_of_the_most_chars_fits_a_soft_key_cell() {
        assert_eq!(FKEY_CHARS, 9);
        assert!(FKEY_CHARS as f32 * CHAR_W <= FKEY_W - 2.0);
        assert_eq!(FKEY_W * FKEYS as f32, W, "four labels across the screen");
        assert_eq!(FKEY_Y + FKEY_H, H);
    }

    #[test]
    fn long_sentences_wrap_into_two_lines_that_fit() {
        assert_eq!(LINE_CHARS, 38);
        let (a, b) = wrap2("RECORDING: PADS WRITE AT THE PLAYHEAD, SNAPPED TO THE ROW");
        assert!(a.chars().count() <= LINE_CHARS && b.chars().count() <= LINE_CHARS, "{a:?} {b:?}");
        assert_eq!(format!("{a} {b}"), "RECORDING: PADS WRITE AT THE PLAYHEAD, SNAPPED TO THE ROW");
        let (a, b) = wrap2("SHORT");
        assert_eq!((a.as_str(), b.as_str()), ("SHORT", ""));
        let (a, b) = wrap2(&"WORD ".repeat(40));
        assert!(a.chars().count() <= LINE_CHARS && b.chars().count() <= LINE_CHARS);
        let (a, _) = wrap2(&"X".repeat(100));
        assert_eq!(a.chars().count(), LINE_CHARS, "a word longer than a line is cut");
    }

    #[test]
    fn pads_and_soft_keys_act_on_the_press_not_the_hold() {
        let mut m = Mapper::new();
        let a = run(&mut m, &[k().with(Key::Pad(5)), k().with(Key::Pad(5)), k(), k().with(Key::F(2)), k()]);
        assert_eq!(a, vec![Action::Pad { pad: 5, shift: false }, Action::Soft { key: 2, shift: false, repeat: false }]);
    }

    #[test]
    fn shift_makes_every_chord_its_second_meaning() {
        let mut m = Mapper::new();
        let s = k().with(Key::Shift);
        let a = run(
            &mut m,
            &[s, s.with(Key::Pad(0)), s, s.with(Key::F(3)), s, s.with(Key::Plus), s, s.with(Key::Play), s, s.with(Key::Rec), s, k()],
        );
        assert_eq!(
            a,
            vec![
                Action::Pad { pad: 0, shift: true },
                Action::Soft { key: 3, shift: true, repeat: false },
                Action::Value { d: 1, shift: true },
                Action::Mute,
                Action::Act,
            ]
        );
        // and without SHIFT they are the first meaning
        let a = run(&mut m, &[k().with(Key::Play), k(), k().with(Key::Rec), k(), k().with(Key::Minus), k()]);
        assert_eq!(a, vec![Action::Play, Action::Rec, Action::Value { d: -1, shift: false }]);
    }

    #[test]
    fn minus_and_plus_repeat_while_held_and_not_before() {
        let mut m = Mapper::new();
        let down = k().with(Key::Plus);
        let mut n = 0;
        for t in 0..(REPEAT_DELAY + 3 * REPEAT_EVERY + 1) {
            let out = m.feed(&down);
            n += out.len();
            if t < REPEAT_DELAY {
                assert!(out.len() <= (t == 0) as usize, "no repeat before the delay (tick {t})");
            }
        }
        assert_eq!(n, 1 + 4, "the press, then one repeat at the delay and one every {REPEAT_EVERY} ticks");
        assert!(m.feed(&k()).is_empty());
        assert_eq!(m.feed(&down).len(), 1, "a new press starts again");
    }

    #[test]
    fn a_soft_key_repeats_and_says_so() {
        let mut m = Mapper::new();
        let down = k().with(Key::F(0));
        let mut reps = 0;
        for _ in 0..(REPEAT_DELAY + 1) {
            for a in m.feed(&down).as_slice() {
                if let Action::Soft { repeat: true, .. } = a {
                    reps += 1;
                }
            }
        }
        assert_eq!(reps, 1);
    }

    #[test]
    fn home_tap_is_the_next_view_shift_home_the_previous_a_hold_the_deck() {
        let mut m = Mapper::new();
        assert_eq!(run(&mut m, &[k().with(Key::Home), k()]), vec![Action::NextView]);
        let s = k().with(Key::Shift);
        assert_eq!(run(&mut m, &[s, s.with(Key::Home), s.with(Key::Home), s, k()]), vec![Action::PrevView]);
        let h = k().with(Key::Home);
        let a = run(&mut m, &vec![h; HOME_HOLD as usize + 4]);
        assert_eq!(a, vec![Action::OpenDeck]);
        assert!(m.feed(&k()).is_empty(), "a hold is not also a tap");
    }

    #[test]
    fn home_with_minus_or_plus_is_the_volume_and_no_view_change() {
        let mut m = Mapper::new();
        let h = k().with(Key::Home);
        let a = run(&mut m, &[h, h.with(Key::Plus), h, h.with(Key::Minus), h, k()]);
        assert_eq!(a, vec![Action::Volume(1), Action::Volume(-1)]);
    }

    #[test]
    fn home_with_another_key_is_not_a_tap() {
        let mut m = Mapper::new();
        let h = k().with(Key::Home);
        let a = run(&mut m, &[h, h.with(Key::Pad(3)), h, k()]);
        assert_eq!(a, vec![Action::Pad { pad: 3, shift: false }]);
    }

    #[test]
    fn two_pads_at_once_are_two_actions_in_pad_order() {
        let mut m = Mapper::new();
        let a = run(&mut m, &[k().with(Key::Pad(9)).with(Key::Pad(2))]);
        assert_eq!(a, vec![Action::Pad { pad: 2, shift: false }, Action::Pad { pad: 9, shift: false }]);
    }

    #[test]
    fn a_tick_of_every_key_at_once_does_not_overflow() {
        let mut m = Mapper::new();
        let all = Keys { pads: [true; 16], f: [true; 4], minus: true, plus: true, shift: true, home: true, play: true, rec: true };
        let out = m.feed(&all);
        assert!(out.len() <= MAX_ACTIONS);
        assert!(out.len() >= 20, "sixteen pads, four soft keys and the rest all arrive: {}", out.len());
    }

    #[test]
    fn the_simulators_stand_ins_reach_every_key() {
        let mut i = Input::default();
        i.grid[7] = true;
        i.top[1] = true;
        i.knob1 = -1;
        i.shoulders = [true, false];
        let k = Keys::from_input(&i);
        assert!(k.pads[7] && k.f[1] && k.minus && !k.plus && k.shift && !k.home);
        let mut i = Input::default();
        i.knob1 = 1;
        i.knob1_press = true;
        i.knob2_press = true;
        i.shoulders[1] = true;
        let k = Keys::from_input(&i);
        assert!(k.plus && k.play && k.rec && k.home);
        assert!(Keys::from_input(&Input::default()).is_idle());
    }

    struct Log(Vec<Keys>);
    impl SnapApp for Log {
        fn snap_tick(&mut self, keys: &Keys) {
            self.0.push(*keys);
        }
    }

    #[test]
    fn a_script_counts_one_press_per_key_and_one_for_a_held_shift() {
        let mut log = Log(Vec::new());
        let mut s = Script::new(&mut log);
        s.tap(Key::Play);
        s.shifted(&[Key::Pad(1), Key::Pad(2), Key::F(0)]);
        s.chord(Key::Rec);
        s.home_and(Key::Plus);
        assert_eq!(s.presses, 1 + (1 + 3) + 2 + 2);
        // and what it sent turns into the right actions
        let mut m = Mapper::new();
        let a: Vec<Action> = log.0.iter().flat_map(|k| m.feed(k).as_slice().to_vec()).collect();
        assert_eq!(
            a,
            vec![
                Action::Play,
                Action::Pad { pad: 1, shift: true },
                Action::Pad { pad: 2, shift: true },
                Action::Soft { key: 0, shift: true, repeat: false },
                Action::Act,
                Action::Volume(1),
            ]
        );
    }
}
