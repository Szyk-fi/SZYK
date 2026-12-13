//! The contract every ROVE OS screen implements. Keeping this trait
//! small is what lets the launcher add more audio tools later without
//! touching the OS or the other apps — that's the "modular app system."

#[path = "music_scales.rs"]
pub mod music_scales;
#[path = "play_kit.rs"]
pub mod play_kit;
#[path = "assign.rs"]
pub mod assign;

use crate::audio::AudioProcessor;
use crate::controller::ControllerState;
use crate::display::FrameBuffer;
use minifb::{Key, KeyRepeat, Window};

/// One frame's worth of control-surface state, matching the real front
/// panel this device is heading toward: a 4x4 button grid, 4 buttons
/// above it, 2 knobs, and a dedicated home button. This replaces an
/// earlier D-pad placeholder now that the real layout is known — see the
/// PCB's 22 switches, which is roughly 16 (grid) + 4 (top) + a couple
/// more not modeled here yet (power, etc).
///
/// `top`/`home`/`nav_*` are edge-triggered (true only the frame a button
/// transitions from up to down) — right for discrete selection. `grid` is
/// raw held-down state instead, since a synth needs to know when a key
/// is released, not just pressed. Knob fields are a delta in "clicks"
/// since the last frame (the sim has no real encoders, so each keypress
/// is one click; positive = clockwise).
#[derive(Default, Clone, Copy)]
pub struct Input {
    /// A hardware parameter-bank edit bypasses the play-view knob mapping.
    pub controller_edit: bool,
    /// Exact menu row for hardware edits; independent of navigation detents.
    pub controller_row: Option<usize>,
    /// 4x4 grid, row-major: `grid[row * 4 + col]`. True while held down.
    pub grid: [bool; 16],
    /// The 4 buttons above the grid (F1-F4). Global quick-nav, not part
    /// of the app-facing control surface -- the OS always shows and
    /// consumes these itself (see os.rs's top bar), the same way it
    /// consumes `home`/`nav_*` below, so apps don't need to check them.
    pub top: [bool; 4],
    pub knob1: i32,
    /// Discrete D-pad/joystick row steps, independent of encoder sensitivity.
    pub navigation_steps: i32,
    /// The plain (non-Slint) sim window's Up/Down arrow keys, as row steps (auto-repeating). The shell adds
    /// them to `navigation_steps` for an app that does not play the stick itself (the arrows are that app's
    /// stick), so a menu scrolls with the arrows there as it does in the Slint shell.
    pub arrow_steps: i32,
    pub knob2: i32,
    /// D-pad left/right steps. ROVE has no encoders: the shell adds
    /// these into `knob2` too (so every menu edits with them), and the play
    /// view uses them on its own to turn the focused dial (play_kit.rs).
    pub nav_x: i32,
    /// Knobs are pushable (a clickable encoder) — real hardware knobs will
    /// be too. Edge-triggered like the other buttons.
    pub knob1_press: bool,
    pub knob2_press: bool,
    /// Always means "back to launcher" — the OS itself consumes this,
    /// apps don't need to check it.
    pub home: bool,
    /// Launcher navigation (arrow keys + Enter). The OS itself consumes
    /// these for the home menu; not part of the app-facing control
    /// surface above, so apps don't need to check them either.
    pub nav_up: bool,
    pub nav_down: bool,
    pub nav_select: bool,
    // --- Play surface: continuous controls an instrument can play with.
    // They only reach an app that asks for them (`App::play_surface`);
    // for every other app the shell keeps using the stick, shoulders and
    // depth sensors for navigation, exactly as before. ---
    /// Joystick, -1..1 each axis, +x right, +y up. Springs to 0.
    pub stick: [f32; 2],
    /// Joystick click (edge).
    pub stick_click: bool,
    /// Depth sensors (left, right): 0 = no hand, rising to 1 as a hand
    /// comes closer. On hardware these are the two time-of-flight
    /// sensors; in the sim, the frame's sensor strips or L2/R2.
    pub hands: [f32; 2],
    /// Optional zone grid of each depth sensor (`zones.rs`): up to 5 x 5 ranges per sensor with status and signal. `None`
    /// on today's path (one closeness number in `hands`); an app that wants zones asks for them and falls back when
    /// they are absent. Filled by `ControllerState::set_zones` on the device (needs the ROI-scan firmware mode, see
    /// docs/DEPTH_IMAGING.md) and by the simulator's sensor model, which says so (`ZoneReading::source`).
    pub zones: [Option<crate::zones::ZoneReading>; 2],
    /// Set by the performance router on the screen's input when nothing owns the performance (MIDI disarmed):
    /// an app that reads the depth sensors itself (Theremin) must then ignore every hand source, including its own
    /// on-screen hands. Defaults to false (armed).
    pub performance_off: bool,
    /// L1 / R1 held state.
    pub shoulders: [bool; 2],
    /// R1 press edge (L1's is reserved for the shell outside play apps).
    pub shoulder_press: [bool; 2],
    /// A touch on an app's own full-screen board (the mixer): what the app
    /// makes of `(part, delta, action)` is its own.
    pub board_touch: Option<(i32, i32, i32)>,
    /// MIDI keyboard: held notes by MIDI number, velocity 1..127 (0 = up).
    pub midi_keys: MidiKeys,
    /// MIDI pitch bend, -1..1.
    pub pitch_bend: f32,
    /// MIDI mod wheel (CC1), 0..1.
    pub mod_wheel: f32,
    /// MIDI channel aftertouch, 0..1.
    pub aftertouch: f32,
    /// How firmly each pad is pressed, 0..1 (0 = not touched). On hardware
    /// the pads are pressure sensitive and the driver fills this in; a
    /// Push 2 supplies note-on velocity and polyphonic aftertouch. Pads
    /// with no pressure data (computer keyboard, gamepad) report
    /// `SIM_PAD_PRESSURE` while held, so a pressure route still does
    /// something audible in the simulator.
    pub pad_pressure: [f32; 16],
    /// How hard each pad was STRUCK, 0..1, while it is held (0 = no strike velocity known: the keyboard, the
    /// gamepad). Push 2 fills this from its note-on velocity (after its velocity curve). It is not pressure: a
    /// soft strike must not read as a lean, and a lean must not change the strike. Read it with `pad_strike`.
    pub pad_velocity: [f32; 16],
    /// An edit from the ASSIGN sheet for the app's router (src/assign.rs); the shell sets it for one frame.
    pub assign: Option<assign::Cmd>,
    /// The ASSIGN sheet is open: the app shows its play view and puts its routing model on the play column.
    pub assign_open: bool,
    /// The platter (`platter.rs`): its angle, its speed and whether a hand is on it. `present` is false where there is
    /// none (a SNAP, a host that runs no platter). An app answers with `App::platter`.
    pub platter: crate::platter::Reading,
}

/// What a held pad with no real pressure data reports (see
/// `Input::pad_pressure`).
pub const SIM_PAD_PRESSURE: f32 = 0.6;

/// 128 MIDI note velocities -- a newtype only because `Default` isn't
/// derived for arrays longer than 32.
#[derive(Clone, Copy, PartialEq)]
pub struct MidiKeys(pub [u8; 128]);

impl Default for MidiKeys {
    fn default() -> Self {
        MidiKeys([0; 128])
    }
}

impl Input {
    /// The strike strength of pad `p` (0..1) for a note-on: the real strike velocity when the controller sent
    /// one, else the pad's pressure (the simulator default or a driver's reading), 0 when neither is known.
    pub fn pad_strike(&self, p: usize) -> f32 {
        if self.pad_velocity[p] > 0.0 { self.pad_velocity[p] } else { self.pad_pressure[p] }
    }
    /// The console has no knobs. Its "first dial" (what a MIDI controller's first encoder turns) is L1 held and the
    /// D-pad's left / right: a coarser or second control next to the plain D-pad one (`dial2`).
    pub fn dial1(&self) -> i32 { self.knob1 + if self.shoulders[0] { self.knob2 } else { 0 } }
    /// D-pad left / right with L1 not held (with L1 held they are `dial1`'s).
    pub fn dial2(&self) -> i32 { if self.shoulders[0] { 0 } else { self.knob2 } }
    const GRID_KEYS: [Key; 16] = [
        Key::Key1,
        Key::Key2,
        Key::Key3,
        Key::Key4,
        Key::Q,
        Key::W,
        Key::E,
        Key::R,
        Key::A,
        Key::S,
        Key::D,
        Key::F,
        Key::Z,
        Key::X,
        Key::C,
        Key::V,
    ];
    const TOP_KEYS: [Key; 4] = [Key::F1, Key::F2, Key::F3, Key::F4];

    /// Merges the keyboard (for testing without hardware) with whatever
    /// the MIDI controller thread has latched into `controller` since the
    /// last frame — both drive the same `Input`, so either works alone or
    /// together.
    ///
    /// `midi_armed` gates only the *pads* (`grid`) the controller
    /// contributes, per the active app's own "MIDI" toggle (F2 -- see
    /// os.rs) so a Push 2 (or any other class-compliant MIDI gear)
    /// sitting there sending notes can't leak into whatever app
    /// happens to be on screen; F1-F4/knobs/home stay live regardless,
    /// since those are OS-level navigation, not an instrument's note
    /// input.
    pub fn poll(window: &Window, controller: &ControllerState, midi_armed: bool) -> Self {
        let pressed = |k| window.is_key_pressed(k, KeyRepeat::No);

        let mut grid = [false; 16];
        for (i, (slot, key)) in grid.iter_mut().zip(Self::GRID_KEYS).enumerate() {
            *slot = window.is_key_down(key)
                || (midi_armed && controller.grid[i].load(std::sync::atomic::Ordering::Relaxed))
                || controller.gamepad_grid[i].load(std::sync::atomic::Ordering::Relaxed)
                || controller.remote_grid[i].load(std::sync::atomic::Ordering::Relaxed);
        }
        let mut top = [false; 4];
        for (i, (slot, key)) in top.iter_mut().zip(Self::TOP_KEYS).enumerate() {
            *slot = pressed(key) || controller.take_top(i);
        }
        // Real pressure where a driver reported it; held pads without any
        // (keyboard, gamepad, a controller that only sends velocity 0)
        // get the simulator default.
        let pad_pressure: [f32; 16] = std::array::from_fn(|i| {
            if !grid[i] {
                return 0.0;
            }
            let real = controller.pad_pressure[i].get();
            if real > 0.0 { real } else { SIM_PAD_PRESSURE }
        });

        // Auto-repeating (unlike `pressed`) so holding the key down keeps
        // spinning the knob instead of needing repeated taps.
        let repeating = |k| window.is_key_pressed(k, KeyRepeat::Yes);
        let knob1 = repeating(Key::RightBracket) as i32 - repeating(Key::LeftBracket) as i32
            + controller.take_knob1_delta();
        // , and . are the D-pad's left/right (ROVE has no encoders):
        // they edit values everywhere and turn the play view's focused dial.
        let dpad_x = repeating(Key::Period) as i32 - repeating(Key::Comma) as i32;
        let knob2 = dpad_x + controller.take_knob2_delta();
        let nav_x = dpad_x + controller.take_nav_x();
        let knob1_press = pressed(Key::Backslash) || controller.take_knob1_press();
        let navigation_steps = controller.take_nav_delta();
        let arrow_steps = repeating(Key::Down) as i32 - repeating(Key::Up) as i32;

        Self {
            grid,
            top,
            knob1,
            navigation_steps,
            arrow_steps,
            knob2,
            nav_x,
            knob1_press,
            knob2_press: pressed(Key::Slash) || controller.take_knob2_press(),
            home: pressed(Key::Escape) || controller.take_home(),
            // The home menu has no knobs of its own to read, so it
            // reuses knob1 (the same encoder every in-app menu
            // browses its own list with) to scroll, and its press to
            // select -- lets a MIDI controller (or the keyboard knob
            // keys) navigate the launcher too, not just arrow keys/
            // Enter, without needing its own separate mapping.
            nav_up: pressed(Key::Up) || knob1 < 0 || navigation_steps < 0,
            nav_down: pressed(Key::Down) || knob1 > 0 || navigation_steps > 0,
            nav_select: pressed(Key::Enter) || knob1_press,
            pad_pressure,
            ..controller.play_surface_input(Self::keyboard_play_surface(window))
        }
    }

    /// Keyboard stand-ins for the play surface (framebuffer runtime):
    /// arrow keys = joystick, O / P = left / right hand over the depth
    /// sensors, K = stick click, 9 / 0 = L1 / R1 held.
    fn keyboard_play_surface(window: &Window) -> Input {
        let down = |k| window.is_key_down(k);
        let axis = |neg, pos| (down(pos) as i32 - down(neg) as i32) as f32;
        Input {
            stick: [axis(Key::Left, Key::Right), axis(Key::Down, Key::Up)],
            stick_click: window.is_key_pressed(Key::K, KeyRepeat::No),
            hands: [if down(Key::O) { 0.7 } else { 0.0 }, if down(Key::P) { 0.7 } else { 0.0 }],
            shoulders: [down(Key::Key9), down(Key::Key0)],
            shoulder_press: [window.is_key_pressed(Key::Key9, KeyRepeat::No), window.is_key_pressed(Key::Key0, KeyRepeat::No)],
            ..Default::default()
        }
    }
}

/// Optional shell services are identified independently of manifest display names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemRole { Mixer, Settings }

/// One line of an instrument's settings, as another app lists it under its
/// own "Plays" row (see `NoteRoute::settings` in note_bus.rs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub label: String,
    pub value: String,
}

/// How one row of the full-width settings menu is drawn (`App::slint_row_shapes`). The menu draws what the
/// app says, never a guess from the text: a number the app can place on its own range is a `Slider`, an
/// on/off is a `Toggle`, a pick from a fixed list is a `Choice`, everything else (a name, an action, a
/// readout) is `Plain`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowShape {
    Group,
    /// Where the value sits on its own range, 0..1 (the fill of the bar).
    Slider(f32),
    Toggle(bool),
    /// Item `index` (from 0) of `count` fixed items.
    Choice(usize, usize),
    Plain,
    /// A number that is only shown (a count, a reading) and cannot be set, so there is no range to place it on.
    Readout,
}

impl RowShape {
    /// A number `v` on `lo..=hi`.
    pub fn slider(v: f32, lo: f32, hi: f32) -> Self {
        RowShape::Slider(if hi > lo && v.is_finite() { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 })
    }
    pub fn choice(index: usize, count: usize) -> Self {
        if count < 2 { RowShape::Plain } else { RowShape::Choice(index.min(count - 1), count) }
    }
    /// What a value says about itself and nothing more: on/off, a percent, a signed or plain 0..1 decimal.
    pub fn from_text(value: &str, group: bool) -> Self {
        if group { return RowShape::Group; }
        let t = value.trim();
        match t.to_ascii_lowercase().as_str() {
            "on" | "yes" | "true" => return RowShape::Toggle(true),
            "off" | "no" | "false" => return RowShape::Toggle(false),
            _ => {}
        }
        if let Some(p) = t.strip_suffix('%') {
            return match p.trim().parse::<f32>() {
                Ok(n) => RowShape::Slider(if p.trim().starts_with('+') || p.trim().starts_with('-') { (n + 100.0) / 200.0 } else { n / 100.0 }.clamp(0.0, 1.0)),
                Err(_) => RowShape::Plain,
            };
        }
        match t.parse::<f32>() {
            Ok(n) if t.contains('.') && (-1.0..=1.0).contains(&n) => RowShape::Slider(if t.starts_with('+') || t.starts_with('-') { (n + 1.0) / 2.0 } else { n }),
            _ => RowShape::Plain,
        }
    }
    /// The bar's fill, for a numeric row.
    pub fn fraction(self) -> Option<f32> {
        if let RowShape::Slider(f) = self { Some(f) } else { None }
    }
    /// The model the menu is drawn from: (kind, level, count). Kinds: 0 plain, 1 slider, 2 toggle, 3 choice.
    pub fn parts(self) -> (i32, f32, i32) {
        match self {
            RowShape::Group | RowShape::Plain | RowShape::Readout => (0, -1.0, 0),
            RowShape::Slider(f) => (1, f.clamp(0.0, 1.0), 0),
            RowShape::Toggle(on) => (2, if on { 1.0 } else { 0.0 }, 2),
            RowShape::Choice(i, n) => (3, i as f32 / (n - 1).max(1) as f32, n as i32),
        }
    }
}

/// One row's real range, declared by the app that edits it: the label as listed, the lowest and highest
/// value the row can take and the step between them (0 = continuous). A row with a step is a pick from
/// `(hi - lo) / step + 1` items (segments, up to 24; more is a slider); one without is a slider.
#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub label: &'static str,
    pub lo: f32,
    pub hi: f32,
    pub step: f32,
    /// A pick from named items instead of a number: the shown value is one of these, in order.
    pub names: &'static [&'static str],
}

impl Range {
    pub const fn new(label: &'static str, lo: f32, hi: f32, step: f32) -> Self {
        Self { label, lo, hi, step, names: &[] }
    }
    /// A row that shows one of `names` (a clock multiplier, a shape).
    pub const fn pick(label: &'static str, names: &'static [&'static str]) -> Self {
        Self { label, lo: 0.0, hi: 0.0, step: 0.0, names }
    }
}

/// The number a row's value starts with ("+3 st", "x1.00", "1204 ms", "-3.0 dB", "4 of 8" is 4).
pub fn leading_number(value: &str) -> Option<f32> {
    let t = value.trim().trim_start_matches(['x', '\u{d7}']);
    let signed = t.starts_with(['+', '-']);
    let body = if signed { &t[1..] } else { t };
    let end = body.char_indices().find(|(_, c)| !(c.is_ascii_digit() || *c == '.')).map_or(body.len(), |(i, _)| i);
    if end == 0 { return None; }
    let n: f32 = body[..end].parse().ok()?;
    Some(if t.starts_with('-') { -n } else { n })
}

impl RowShape {
    /// A numeric row of `range`, placed where its shown value sits on the range the app declared.
    pub fn in_range(value: &str, range: &Range) -> Self {
        if !range.names.is_empty() {
            return range.names.iter().position(|n| *n == value.trim()).map_or(RowShape::Plain, |i| RowShape::choice(i, range.names.len()));
        }
        let Some(n) = leading_number(value) else { return RowShape::Plain };
        if range.step > 0.0 {
            let items = ((range.hi - range.lo) / range.step).round() as usize + 1;
            if (2..=24).contains(&items) {
                return RowShape::choice((((n - range.lo) / range.step).round().max(0.0)) as usize, items);
            }
        }
        RowShape::slider(n, range.lo, range.hi)
    }
}

/// Gives the rows an app lists under its note source's "Plays" row (the instrument's own settings, indented)
/// the ranges that instrument published (`NoteRoute::labelled_shapes`); the other rows keep their shape. A
/// setting that reads on/off stays a toggle.
pub fn place_route_shapes(shapes: &mut [RowShape], rows: &[(String, String, bool)], routed: &[(String, RowShape)]) {
    // An entry for a row the app does not list (its "Plays" row) must not hold up the ones after it.
    let routed: Vec<(String, RowShape)> = routed.iter().filter(|(l, _)| rows.iter().any(|r| r.0 == *l)).cloned().collect();
    let routed = &routed[..];
    let mut next = 0;
    for ((label, value, _), shape) in rows.iter().zip(shapes.iter_mut()) {
        if let Some((l, placed)) = routed.get(next) {
            if l == label {
                next += 1;
                if !matches!(RowShape::from_text(value, false), RowShape::Toggle(_)) { *shape = *placed; }
            }
        }
    }
}

/// Gives the rows named in `picks` (matched by trimmed label) the segments of their declared items, where the row
/// would otherwise be `Plain`: the app states the list, nothing is probed.
pub fn place_picks(shapes: &mut [RowShape], rows: &[(String, String, bool)], picks: &[Range]) {
    for (shape, (label, value, group)) in shapes.iter_mut().zip(rows) {
        if *group || !matches!(shape, RowShape::Plain) { continue; }
        if let Some(r) = picks.iter().find(|r| r.label == label.trim()) { *shape = RowShape::in_range(value, r); }
    }
}

/// The shapes of `rows` where the app declares each row's range (matched by trimmed label); a row
/// without an entry reads from its own text (on/off, percent, 0..1).
pub fn shapes_ranged(rows: &[(String, String, bool)], ranges: &[Range]) -> Vec<RowShape> {
    rows.iter()
        .map(|(l, v, g)| {
            if *g { return RowShape::Group; }
            let text = RowShape::from_text(v, false);
            if !matches!(text, RowShape::Plain) { return text; }
            ranges.iter().find(|r| r.label == l.trim()).map_or(text, |r| RowShape::in_range(v, r))
        })
        .collect()
}

/// The shapes of `rows` when the app can place only some of them by label (the rest read from their text).
/// Rows an app lists for another app's instrument settings come through as text.
pub fn shapes_by_label(rows: &[(String, String, bool)], place: impl Fn(&str) -> Option<RowShape>) -> Vec<RowShape> {
    rows.iter().map(|(l, v, g)| if *g { RowShape::Group } else { place(l.as_str()).unwrap_or_else(|| RowShape::from_text(v, false)) }).collect()
}

/// The three models the menu draws `n` rows from, starting at list row `first`: (kinds, levels, counts).
/// A window that does not lie inside the shapes (a list the app did not describe) draws plain.
pub fn shape_models(shapes: &[RowShape], first: usize, n: usize) -> (Vec<i32>, Vec<f32>, Vec<i32>) {
    let ok = first + n <= shapes.len();
    let p: Vec<(i32, f32, i32)> = (0..n).map(|k| if ok { shapes[first + k].parts() } else { (0, -1.0, 0) }).collect();
    (p.iter().map(|x| x.0).collect(), p.iter().map(|x| x.1).collect(), p.iter().map(|x| x.2).collect())
}

/// The shapes a row list says by its text alone (what `App::slint_row_shapes` starts from).
pub fn shapes_from_text(rows: &[(String, String, bool)]) -> Vec<RowShape> {
    rows.iter().map(|(_, v, g)| RowShape::from_text(v, *g)).collect()
}

/// One saved parameter of a runtime copy of an app (the patch file keeps a list of these per copy): the
/// control's label, what it shows, and, when the app can say, its position 0..1 (what restores it exactly).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Param {
    pub label: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub norm: Option<f32>,
}

/// One line of the shell's preset list (the preset system, `presets`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetEntry {
    pub name: String,
    pub category: String,
    /// dark / bright / sparse / dense / static / moving ... (free text, one word).
    pub character: String,
    /// One plain line: what the sound is for. Empty only for a legacy store that never had one.
    pub purpose: String,
    pub user: bool,
}

/// What an app that keeps its own preset store offers the shell's preset sheet (`App::presets`).
pub trait PresetSource {
    fn entries(&self) -> Vec<PresetEntry>;
    /// The app's categories, in the order the chips show them.
    fn categories(&self) -> Vec<String>;
    /// The entry loaded now, when it is still the one on the panel.
    fn current(&self) -> Option<usize>;
    fn load(&mut self, idx: usize) -> bool;
    /// Back to the app's initial sound.
    fn init(&mut self);
    /// Saves the sound as a user preset and returns its index in `entries`.
    fn save_user(&mut self, name: &str, category: &str) -> Result<usize, String>;
    fn randomize(&mut self, seed: u64);
    fn mutate(&mut self, seed: u64);
    /// An app with its own favourites answers here; `None` leaves them to the shell's store.
    fn favourite(&self, _idx: usize) -> Option<bool> { None }
    fn set_favourite(&mut self, _idx: usize, _on: bool) -> bool { false }
    /// Why entry `idx` cannot be loaded (a saved board that does not read back). The sheet lists it greyed with this
    /// text instead of dropping it, so a player's own work never just vanishes.
    fn unreadable(&self, _idx: usize) -> Option<String> { None }
    /// What the app calls one entry in the plural ("boards", "presets"): the sheet's count line uses it.
    fn noun(&self) -> &'static str { "presets" }
    /// The category the sheet's SAVE files a new entry under when no category is being browsed (`None`: the sheet picks
    /// the loaded entry's category, else the first one).
    fn user_category(&self) -> Option<String> { None }
    /// Whether the player's own entries can be renamed and deleted from the sheet.
    fn manages_user(&self) -> bool { false }
    /// Renames the player's own entry `idx`; returns its (new) index.
    fn rename_user(&mut self, _idx: usize, _name: &str) -> Result<usize, String> { Err("This app cannot rename here".into()) }
    /// Deletes the player's own entry `idx`.
    fn delete_user(&mut self, _idx: usize) -> Result<(), String> { Err("This app cannot delete here".into()) }
}

pub trait App {
    /// The app's parameters as the patch file keeps them for a copy of the app (empty = this app does not
    /// save any). Apps built on the shared play kit answer from their controls.
    fn instance_params(&self) -> Vec<Param> { Vec::new() }
    /// Puts saved parameters back (a copy is rebuilt from the patch file, or made from another one).
    fn restore_params(&mut self, _saved: &[Param]) {}
    /// An app that keeps its own preset store answers here with a wrapper the shell's preset sheet can browse (see
    /// `presets`); the others get the generic path when `assets/presets/<app>.json` exists.
    fn presets(&mut self) -> Option<&mut dyn PresetSource> { None }
    /// An app with its own on-screen button for its presets answers `true` once per press; the shell then opens the
    /// same preset sheet an F2 hold opens.
    fn take_preset_request(&mut self) -> bool { false }
    /// Configured live routes, frozen buffers, or external control outputs that
    /// must continue after leaving this screen. Transport is handled separately.
    fn needs_background_audio(&self) -> bool { false }
    fn system_role(&self) -> Option<SystemRole> { None }
    /// Only apps that meaningfully consume performance pads can own the pad lock.
    fn supports_pad_lock(&self) -> bool { false }
    /// Host-owned keyboard/pad focus, independent of the visible screen.
    fn set_performance_active(&mut self, _active: bool) {}
    /// Drop a screen-only gesture while keeping routed keyboard/pad voices alive.
    fn on_performance_blur(&mut self) {}
    /// True for an instrument that plays the joystick, depth sensors,
    /// L1/R1 and MIDI keyboard itself (see the `Input` play-surface
    /// fields). The shell then stops using those for navigation while
    /// this app is on screen.
    fn play_surface(&self) -> bool { false }
    /// True for a play-surface app with no play column that still uses L1
    /// itself (the Studio: L1 held + arrows = tempo, L1 + R1 = previous view).
    /// Without it the shell blanks L1 in such an app's screen.
    fn owns_shoulders(&self) -> bool { false }
    /// What the app asks of the platter's motor this frame (`platter.rs`): a speed, a torque limit, a feel. `None`: the
    /// app does not use the platter (the motor is off and the shell shows the stick).
    fn platter(&self) -> Option<crate::platter::Motor> { None }

    // ---- the wide canvas (`ui_kit/pan.rs`, docs/WIDE_CANVAS.md): all defaults, so an app that is not wide never sees it ----
    /// An app whose picture is wider than the screen answers with its panels; the shell then pans it (platter, slider,
    /// finger, D-pad) and calls `paint_window` instead of `slint_extra`. Default: not wide.
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> { None }
    /// The 800 x 432 RGBA window of a wide app's canvas, the canvas shifted left by `view_x` pixels. The app paints only
    /// what shows (never the whole canvas) and leaves the edge strips and the slider to the shell.
    fn paint_window(&mut self, view_x: i32, w: i32, h: i32) -> Vec<u8> { let _ = (view_x, w, h); Vec::new() }
    /// A touch for a wide app: `x` in window pixels, `view_x` the view offset latched when the finger came down (a
    /// canvas x is `x + view_x`); `(-1, -1)` is the lift. True when the press landed on one of the app's controls (the
    /// finger then belongs to it, even while the view moves); false when it landed on nothing (the shell pans).
    fn slint_pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool { let _ = view_x; self.slint_pointer_pick(x, y); true }
    /// The panel the app wants in view now (returned once, then cleared): a tap that opens something on another panel.
    fn focus_panel(&mut self) -> Option<usize> { None }
    /// A D-pad left (-1) or right (+1) the app had no use for inside its panel, returned once: the shell hops a panel.
    fn take_panel_hop(&mut self) -> i32 { 0 }
    /// True while the app shows something that covers the whole window (a keyboard): no slider, no edge strips, no pan.
    fn wide_modal(&self) -> bool { false }
    /// True for a wide app that draws its own position bar over the shell's slider strip (the strip still pans, and the
    /// platter-mode tile is not offered: the app keeps the platter). Dexed's slide.
    fn wide_own_bar(&self) -> bool { false }
    /// The pan settings (turns per panel, direction, momentum, detents).
    fn pan_settings(&self) -> crate::ui_kit::pan::PanSettings { crate::ui_kit::pan::PanSettings::default() }
    /// The shared play column (see play_kit.rs) when the app is on its
    /// play view; `None` shows the usual parameter list instead.
    fn play_column(&self) -> Option<PlayColumn> { None }
    /// ASSIGN (src/assign.rs): the routing sheet's model while the sheet is open. A kit app puts it on its play
    /// column; the runtime answers for every other app from its menu rows. `None`: nothing to assign here.
    fn assign_view(&self) -> Option<assign::AssignView> { self.play_column().and_then(|c| c.assign).map(|b| *b) }
    /// The app can be routed, so the shell shows its ASSIGN button.
    fn assign_available(&self) -> bool { self.play_column().is_some() }
    /// An app that is not a play-surface app has the stick, the hands or the pads assigned to a parameter: the shell
    /// hands those over instead of navigating with them. (Only the runtime wrapper answers.)
    fn assign_takes_surface(&self) -> bool { false }
    /// How the app takes part in ASSIGN (only the runtime wrapper knows; used by the registry audit).
    fn assign_routing(&self) -> assign::Routing { assign::Routing::Unknown }
    /// The app maps its own expression settings onto the sheet (Plaits) instead of using the shared engine.
    fn assign_own(&self) -> bool { false }
    /// The one line every screen spends above the F bar. Derived from what
    /// the app is showing, so an app can't advertise a control that its
    /// current view ignores; override only for a screen with its own verbs.
    fn hint(&self) -> String {
        match self.play_column() {
            Some(col) => hints::play(&col.layer).into(),
            None if self.play_surface() => hints::MENU_OF_PLAY_APP.into(),
            None => hints::LIST.into(),
        }
    }
    /// The action F3 will perform, supplied by the app rather than inferred by name.
    fn transport_action(&self) -> Option<&'static str> {
        self.running().map(|running| if running { "STOP" } else { "PLAY" })
    }

    /// Called once when the launcher switches into this app.
    fn on_enter(&mut self) {}

    /// Called once when the user backs out to the home screen.
    fn on_exit(&mut self) {}

    /// An app the user asked to go to from inside this one (the Mixer's
    /// strip names), taken once by the shell.
    fn take_jump(&mut self) -> Option<String> {
        None
    }

    /// Points audio input `port` (0 = the main one) at AudioBus source
    /// `source` (None = nothing). An effect answers true; a Rig uses this
    /// to chain the voice into its effects without the menus.
    fn set_audio_input(&mut self, _port: usize, _source: Option<usize>) -> bool {
        false
    }

    /// Sets up CV lane `lane` as `spec` (CV Tools answers true): a Rig's
    /// "move a dial" mover.
    fn set_cv_lane(&mut self, _lane: usize, _spec: &CvLaneSpec) -> bool {
        false
    }

    /// The awake lane aimed at ModBus input `target`, if any, and what it is.
    fn cv_lane_for(&self, _target: usize) -> Option<(usize, CvLaneSpec)> {
        None
    }

    /// Every awake lane aimed at ModBus input `target` (several sources stack on one dial), oldest first.
    fn cv_lanes_for(&self, target: usize) -> Vec<(usize, CvLaneSpec)> {
        self.cv_lane_for(target).into_iter().collect()
    }

    /// Puts lane `lane` to sleep and unroutes it.
    fn clear_cv_lane(&mut self, _lane: usize) -> bool {
        false
    }

    /// The next lane a new modulation can take (CV Tools: the first asleep
    /// or unrouted one, growing the count if none).
    fn free_cv_lane(&self) -> Option<usize> {
        None
    }

    fn tick(&mut self, input: &Input);

    fn draw(&mut self, fb: &mut FrameBuffer);

    /// Creates this app's processor when its lazy factory is first opened.
    /// The registry installs a dormant proxy at startup; active transports,
    /// routes, tails and visible screens keep it awake. Closing an idle app
    /// suspends DSP without discarding its settings or recordings.
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        None
    }

    /// Whether this app has some notion of a startable/stoppable thing
    /// (e.g. Anemone/Madness's per-shape `Running`, the Sequencer's
    /// transport) and, if so, its current state -- what the OS's global
    /// Start/Stop button (F3, see os.rs) reflects and controls. `None`
    /// means this app has no such concept, and F3 does nothing while it's
    /// active. Read-only; see `toggle_running` for the action.
    fn running(&self) -> Option<bool> {
        None
    }

    /// True while the app is playing by itself: a sequencer, scape, generator, loop or player that was started and
    /// keeps going with nobody holding a key. Such an app keeps playing when you leave it (it is not "a held
    /// note"; only held keys, pads and gates are released on a leave, see `app_runtime::LazyApp::leave_blockers`).
    /// Default: the transport reports running. Override when `running()` reports only part of the app
    /// (Anemone: one of eight shapes, the focused one).
    fn self_running(&self) -> bool { self.running() == Some(true) }
    /// Toggles whatever `running()` reports, if anything. Default: no-op,
    /// matching the default `running() -> None`.
    fn toggle_running(&mut self) {}
    /// STOP (this app) and PANIC call this on an app that has something of its own to stop: a loop that is
    /// playing, a recorded take, a drone, a self-running generator, a held voice the runtime cannot see.
    /// The runtime wrapper (`app_runtime::LazyApp`) has already, for EVERY app, stopped its transport
    /// (`running()` -> `toggle_running()`), released all held keys and pads (one empty `tick`), muted the
    /// output with a short fade and put the DSP to sleep; override this only for state those cannot reach
    /// (a looper that would resume its loop, delay/reverb memory you want cleared, a sampler voice).
    /// Never called from the audio thread; keep it cheap and allocation-free-by-design (flip atomics).
    fn silence(&mut self) {}
    /// The one entry the shell calls for STOP (this app): stops its sound, whatever the app is. Implemented by
    /// the runtime wrapper for every registered app; an app does not override it.
    fn stop_sound(&mut self) { self.silence(); }
    /// True while STOP / PANIC / leaving has put the app to sleep (until it is touched again). The runtime wrapper answers.
    fn is_stopped(&self) -> bool { false }
    /// Why leaving the app would not stop it (patched, pinned, ...); empty = it stops. Runtime wrapper only; for tests and docs.
    fn leave_blockers(&self) -> Vec<&'static str> { Vec::new() }
    /// What the Rove screen's extra button does (see `RoveExtra::action`).
    fn rove_action(&mut self) {}

    /// Whether this screen wants the *entire* device screen to itself
    /// -- no OS-drawn bottom bar composited on top (see `Os::run`).
    /// `false` (the default) for every ordinary instrument/menu
    /// screen; Retro's game video is the one real user of this so far
    /// (see `apps::retro::RetroApp`), since a game filling the whole
    /// screen with an F1-F4 strip painted over its bottom edge would
    /// defeat the entire point of "full screen".
    fn wants_fullscreen(&self) -> bool {
        false
    }

    /// Whether this app has its own notion of a grid-wide input mode
    /// (e.g. the Sequencer's Step-sequencing vs. Pad Perform, which
    /// both claim the *entire* 4x4 grid for two different, mutually
    /// exclusive things) and, if so, that mode's short label -- what
    /// the OS's global F2 button (normally "Pad Lock", see os.rs/
    /// slint_home_live.rs) shows and controls instead, while this app
    /// is active. `None` (every app but the Sequencer today) leaves
    /// F2 as Pin. Read-only; see `toggle_grid_mode` for the action.
    /// Deliberately not a fit for something track-scoped like the
    /// Sequencer's own Grid Edit (see its `Selection::GridEdit`) --
    /// that stays a per-track menu toggle, since a single global
    /// button can't say *which* track without more context than F2
    /// has.
    fn grid_mode_label(&self) -> Option<&'static str> {
        None
    }

    /// Cycles whatever `grid_mode_label` reports. Default: no-op,
    /// matching the default `grid_mode_label() -> None`.
    fn toggle_grid_mode(&mut self) {}

    /// Called once per frame for *every installed app*, not just the
    /// active one (see `Os::run`'s loop) -- for continuous background
    /// work that has to keep happening no matter what's on screen, the
    /// same way audio processors already do (see `audio_processor`),
    /// but that isn't audio and so doesn't belong on the real-time
    /// audio thread. The one real use so far is CV Out (`apps/cv_out.
    /// rs`) sending its channels out over MIDI CC: that's blocking OS
    /// I/O, which must never run on the audio callback (a stall there
    /// is exactly the kind of real-time deadline miss that causes
    /// audible glitching), so it happens here, driven from the main
    /// thread's existing per-frame loop instead. Default: nothing.
    fn background_tick(&mut self) {}

    /// Draw this app's full-screen design for the second (4K) viewer, a
    /// 1920x1080 logical canvas (`crate::viewer`). Return `false` (the
    /// default) to have the viewer mirror the app's normal screen instead,
    /// so no app has to do anything for a second display to work.
    fn viewer_draw(&mut self, _frame: &mut crate::viewer::ViewerFrame) -> bool {
        false
    }

    /// The same for one of the two 4K outputs (`output` is 0 or 1, `viewer::OUTPUTS`). The default gives
    /// output 0 the app's `viewer_draw` and leaves output 1 to the mirror; an app overrides this to give
    /// each display its own picture (or the same picture on both, as Liquid Light does).
    fn viewer_draw_output(&mut self, output: usize, frame: &mut crate::viewer::ViewerFrame) -> bool {
        output == 0 && self.viewer_draw(frame)
    }

    /// A bespoke Slint panel's touch area reporting a raw pointer
    /// position, in pixels relative to whatever origin that panel's
    /// own `.slint` markup defines (see the callback it wires up) --
    /// for the one app that needs point-and-click rather than
    /// knob-only input instead of a menu row. Default: nothing. The
    /// one real use so far is Settings' color wheel (`apps/settings.
    /// rs`): `x`/`y` are the click offset from the wheel's center.
    #[allow(dead_code)] // not used by the main binary
    fn slint_library_search(&mut self, _query: &str) {}
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        let _ = (x, y);
    }

    /// Extra pad colors this app wants on a physical controller right
    /// now, beyond whatever's currently held (see `Os::update_leds`,
    /// which only asks the active app -- so this never fires for an
    /// app that isn't on screen; a held pad always wins over this,
    /// showing red, since that's a note actually playing *right now*).
    /// Default: nothing extra. The one real use so far is the
    /// Sequencer, whose programmed-but-not-currently-playing steps
    /// show green, and whose playhead shows red while it's on an
    /// active step -- see `apps/sequencer.rs`.
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        [crate::led_output::PadColor::Off; 16]
    }

    /// Real menu-list rows `(name, value, is_group)` for an alternate
    /// renderer (a live Slint screen, see examples/slint_*_live.rs)
    /// instead of `draw`'s own embedded_graphics list. Named
    /// `slint_*` rather than reusing each app's own `display_rows`/
    /// etc. so overriding these here can just forward to that
    /// existing inherent method without any name collision. Default:
    /// empty (an app with nothing menu-like to show).
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        Vec::new()
    }

    /// Bulk numbers for a bespoke Slint panel (a waveform, a spectrum) that must not ride in a
    /// menu row: rows are text for the generic list and overflow it. Layout is the app's own
    /// contract with its panel. Default: none.
    /// Pictures for a panel that draws real bitmaps (the DJ waveforms): (width, height, RGBA bytes) each.
    fn slint_images(&self) -> Vec<(u32, u32, Vec<u8>)> {
        Vec::new()
    }
    fn slint_visual(&self) -> Vec<f32> {
        Vec::new()
    }
    /// What a bespoke Slint panel shows when it is not shaped like `slint_rows`: `(text, numbers, picker entries)`.
    /// Busker's Perform screen is the one user (`apps/busker/rackui.rs` says the layout). Default: none.
    /// A host app (Busker) asks the shell to open another app full screen by name, once.
    /// The shell remembers the host and offers a way back; apps that never ask return None.
    fn take_open_request(&mut self) -> Option<String> { None }
    fn slint_panel(&self) -> Option<(Vec<String>, Vec<f32>, Vec<String>)> { None }

    /// The settings a sequencer-like app lists under the instrument it plays,
    /// so the instrument can be dialled in from there. Apps built on the
    /// shared play kit and the Mutable Instruments kit answer from their
    /// controls; any other app falls back to its menu rows, read-only.
    fn instrument_settings(&self) -> Vec<Setting> {
        self.slint_rows().into_iter().filter(|(_, _, group)| !group).map(|(label, value, _)| Setting { label, value }).collect()
    }

    /// Steps setting `index` of `instrument_settings` by `delta` clicks.
    /// Nothing happens for an app whose settings are read-only.
    fn adjust_setting(&mut self, _index: usize, _delta: i32) {}

    /// Double-tap on a dial: puts the setting called `label` back to the value the app started with
    /// (`defaults.rs`). `LazyApp` answers for every installed app; false = nothing to reset.
    fn reset_setting(&mut self, _label: &str) -> bool { false }
    /// Double-tap on menu row `row` (an index into `slint_rows`): same, for a row of the full menu.
    fn reset_row(&mut self, _row: usize) -> bool { false }
    /// A tap on the dial of the setting called `label` on an app's own panel: the app picks that setting (the D-pad
    /// then changes and resets it), if it has such a pick (the glass panels of `szyk_kit` do). False = not taken.
    fn focus_setting(&mut self, _label: &str) -> bool { false }
    /// What audio input `port` of an effect listens to now: `None` = this app has no such input (or does not say), `Some(None)` =
    /// the input hears nothing, `Some(Some(i))` = bus source `i`. The shell uses it to tell the player an effect has no input.
    fn audio_input_source(&self, _port: usize) -> Option<Option<usize>> { None }
    /// Whether a tap on a menu row also presses SELECT (most apps: a tap opens or runs the row). False where SELECT means
    /// something else on a row (the glass panels' apps: it resets the setting), so a tap only selects.
    fn row_tap_presses_select(&self) -> bool { true }

    /// Explicit capability: controller banks may edit these without ticking
    /// the app's transport a second time. Other apps use
    /// their normal menu input, once per frame.
    fn controller_settings(&self) -> Option<Vec<Setting>> {
        None
    }
    /// Edits the matching entry of controller_settings. Its index space can
    /// differ from an instrument's sequencer-facing settings or visible menu.
    fn controller_adjust(&mut self, index: usize, delta: i32) {
        self.adjust_setting(index, delta);
    }
    /// Select a controller parameter in the app's own view, without editing it.
    fn controller_select(&mut self, _index: usize) {}

    /// Which row `slint_rows` should show as selected.
    #[allow(dead_code)] // not used by the main binary
    fn slint_scale_info(&self) -> Option<music_scales::ScaleInfo> { None }

    fn slint_selected(&self) -> usize {
        0
    }

    /// `slint_rows`, windowed to at most `visible` rows around the
    /// current selection -- default just returns everything in one
    /// "window" with no scroll indicators, correct for any app whose
    /// list is short enough to never need scrolling; an app with a
    /// longer real list overrides this with real
    /// `ParamList::centered_scroll_window`-backed windowing (see e.g.
    /// `PlaitsApp::windowed_rows`). Returns `(window,
    /// selected_index_in_window, has_more_above, has_more_below)`.
    fn slint_windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        // Every app's menu is windowed, so a long list does not run off the bottom of the screen (into the F-button
        // bar). It moves one PAGE at a time, like the full-width menu: row n always sits in the same slot of its page,
        // and a step down the list changes the highlight, not the place of every row (docs/LAYOUT_STABILITY.md).
        let rows = self.slint_rows();
        let selected = self.slint_selected().min(rows.len().saturating_sub(1));
        let visible = visible.max(1);
        let a = selected / visible * visible;
        let b = (a + visible).min(rows.len());
        let more_below = b < rows.len();
        MENU_SCROLL.with(|m| m.set((a, rows.len(), b - a)));
        (rows[a..b].to_vec(), selected - a, a > 0, more_below)
    }

    /// How each row of `slint_rows` is drawn in the full-width menu (same length and order). The default
    /// reads only what the text states about itself (on/off, a percent, a 0..1 decimal); an app whose values
    /// carry a unit ("120 ms", "+3 st", "Q 2.0") overrides it with the real range, so the bar's fill is the
    /// value's true place and not a guess. `registry::row_shape_tests` holds every app to this.
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        shapes_from_text(&self.slint_rows())
    }

    /// The shapes of `instrument_settings`, one per setting (the zoomed patch page draws a slider for each). A kit
    /// app answers from its controls; any other reads the text of the value.
    fn setting_shapes(&self) -> Vec<RowShape> {
        let settings = self.instrument_settings();
        // The default settings are the menu rows themselves (groups left out): then they are drawn as the menu draws them.
        let rows = self.slint_rows();
        let shapes = self.slint_row_shapes();
        if shapes.len() == rows.len() {
            let listed: Vec<(&(String, String, bool), RowShape)> = rows.iter().zip(shapes).filter(|(r, _)| !r.2).collect();
            if listed.len() == settings.len() && listed.iter().zip(&settings).all(|((r, _), s)| r.0 == s.label) {
                return listed.into_iter().map(|(_, sh)| sh).collect();
            }
        }
        settings.iter().map(|s| RowShape::from_text(&s.value, false)).collect()
    }

    /// Real fader-level fraction (0..1) per windowed row, aligned with
    /// `slint_windowed_rows`' own window -- `None` per row for an app
    /// with nothing level-like to show (every app except Mixer).
    #[allow(dead_code)] // the Slint front end (examples/) calls it, not the main binary
    fn slint_levels(&mut self, visible: usize) -> Vec<Option<f32>> {
        let _ = visible;
        Vec::new()
    }

    /// Bespoke live state a specific app's live Slint screen wants
    /// beyond the generic `slint_rows`/`slint_levels` list -- e.g.
    /// Plaits' engine-select dots + real analyzer. Default: none.
    /// Named/shaped this way (an enum a caller matches on) rather
    /// than requiring a downcast from `Box<dyn App>`, since the real
    /// `Registry` only ever hands apps out as that trait object.
    fn slint_extra(&mut self) -> SlintExtra {
        SlintExtra::None
    }

    /// A window of its own, beside the device's, if this app has one open: its
    /// title and what to show in it, asked for every frame. Only the Slint
    /// shell shows them (O&C, whose four modules can each have one).
    fn popout(&mut self) -> Option<(String, ScreenExtra)> {
        None
    }
    /// A key pressed (or released) in that window; `key` is the key's text as
    /// Slint reports it (arrow keys are its private-use characters).
    fn popout_key(&mut self, _key: &str, _pressed: bool) {}
    /// The player closed that window.
    fn popout_closed(&mut self) {}
}

/// Turns a series of samples into real connected line-segment
/// geometry (not a bar chart) for a live Slint screen -- each
/// consecutive pair of samples becomes one rotated, positioned
/// rectangle, since Slint has no native polyline primitive. Assumes a
/// fixed `width_px`/`height_px` canvas (the live screens size their
/// curve panels to match exactly what this was computed for, rather
/// than a stretchy container, so the angles come out right).
/// `centered`: true maps -1..1 samples around the vertical middle
/// (an oscillator/LFO/oscilloscope trace); false maps 0..1 samples up
/// from the bottom (a filter response or envelope curve). Returns
/// parallel `(mid_x, mid_y, length, angle_deg)` arrays, one entry per
/// segment (samples.len() - 1 of them), all in pixels except the
/// angle.
#[allow(dead_code)] // not used by the main binary
pub fn polyline_segments(samples: &[f32], width_px: f32, height_px: f32, centered: bool) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
    if samples.len() < 2 {
        return (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    }
    let n = samples.len();
    let point = |i: usize| -> (f32, f32) {
        let x = i as f32 / (n - 1) as f32 * width_px;
        let s = samples[i];
        let y = if centered { height_px / 2.0 - s.clamp(-1.0, 1.0) * (height_px / 2.0) } else { height_px - s.clamp(0.0, 1.0) * height_px };
        (x, y)
    };
    let mut mid_x = Vec::with_capacity(n - 1);
    let mut mid_y = Vec::with_capacity(n - 1);
    let mut length = Vec::with_capacity(n - 1);
    let mut angle = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let (x0, y0) = point(i);
        let (x1, y1) = point(i + 1);
        let dx = x1 - x0;
        let dy = y1 - y0;
        mid_x.push((x0 + x1) / 2.0);
        mid_y.push((y0 + y1) / 2.0);
        length.push((dx * dx + dy * dy).sqrt().max(0.5));
        angle.push(dy.atan2(dx).to_degrees());
    }
    (mid_x, mid_y, length, angle)
}

/// See `App::slint_extra`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub enum SlintExtra {
    Studio(StudioExtra),
    Daw(DawExtra),
    Seq(SeqExtra),
    Chop(ChopExtra),
    None,
    Plaits(PlaitsExtra),
    Controller(ControllerExtra),
    Analyzer(AnalyzerExtra),
    Voltage(VoltageExtra),
    Cascade(CascadeExtra),
    Shape(ShapeVisual),
    Bloom(BloomVisual),
    Nebula(NebulaExtra),
    Pams(PamsExtra),
    Orbit(OrbitExtra),
    Prism(PrismExtra),
    Nautilus(NautilusExtra),
    Sequencer(SequencerExtra),
    Clouds(CloudsExtra),
    Beads(BeadsExtra),
    Sylph(SylphExtra),
    BlackHole(BlackHoleExtra),
    QueenOfPentacles(QueenOfPentaclesExtra),
    NaturalGate(NaturalGateExtra),
    TuringMachine(TuringMachineExtra),
    Rainmaker(RainmakerExtra),
    Starlab(StarlabExtra),
    Warps(WarpsExtra),
    Mixer(MixerExtra),
    CvOut(CvOutExtra),
    Magnito(MagnitoExtra),
    Theme(ThemeExtra),
    Tonestack(TonestackExtra),
    SampleDrum(SampleDrumExtra),
    Visualizer(VisualizerExtra),
    VectorFilter(VectorFilterExtra),
    Forge(ForgeExtra),
    Retro(RetroExtra),
    Collection(CollectionExtra),
    Portal(PortalExtra),
    Oracle(OracleExtra),
    Pulsar(PulsarExtra),
    Tinkertone(TinkertoneExtra),
    Norns(NornsExtra),
    Grid(GridExtra),
    Atlas(AtlasExtra),
    Screen(ScreenExtra),
    Rev2(Rev2Extra),
    Rove(RoveExtra),
    /// Sorter's own panel (flavour_sampler_sorter.slint).
    Sorter(crate::apps::sorter::SorterExtra),
    /// Projects' own panel (flavour_tape_projects.slint).
    Projects(ProjectsExtra),
    /// Vector Filter's menu, in the glass flavour's own look (flavour_glass_vf_menu.slint).
    VfMenu(VfMenuExtra),
    /// Tessera's play screen: patch bar, section strip, unit chips and twelve dials (flavour_glass_tessera.slint).
    Tessera(TesseraExtra),
    /// Membrane, Murmur, Bent and Graft: one glass frame, four pictures (flavour_glass_szyk.slint and its four panels).
    Szyk(SzykExtra),
}

/// `raw` squeezed or stretched to `n` points for the Rove graph.
#[allow(dead_code)]
pub fn resample_trace(raw: &[f32], n: usize) -> Vec<f32> {
    if raw.len() < 2 || n < 2 {
        return Vec::new();
    }
    (0..n).map(|i| raw[(i * (raw.len() - 1) / (n - 1)).min(raw.len() - 1)].clamp(-1.0, 1.0)).collect()
}

/// A level meter reading for a trace: 0..1 over -48..0 dB, and its text.
#[allow(dead_code)]
pub fn trace_level(trace: &[f32]) -> (f32, String) {
    let peak = trace.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let db = if peak > 0.0001 { 20.0 * peak.log10() } else { -60.0 };
    (((db + 48.0) / 48.0).clamp(0.0, 1.0), format!("{db:.1} dB"))
}

/// The Rove instrument screen (examples/slint_common/rove_screen.slint): the
/// same layout for every app that adopts it. All of it is live state.
#[derive(Default, Clone)]
#[allow(dead_code)] // read by the Slint front end
pub struct RoveExtra {
    /// Which picture the graph panel draws: 0 scope line, 1 spectrum bars,
    /// 2 concentric rings, 3 grain scatter, 4 filled curve, 5 step segments,
    /// 6 mirrored envelope, 7 grain cloud (from `grains`).
    pub graph: u8,
    /// The module's coloured selector LEDs (0xRRGGBB) and the lit one (-1 none).
    pub leds: Vec<u32>,
    pub led_active: i32,
    /// The text of each selector chip, when the app wants its own ("L7" for lane 7); empty = the screen numbers them.
    pub led_labels: Vec<String>,
    /// Grains for graph 7: [position 0..1, height 0..1 (pan or pitch), size 0..1, envelope 0..1].
    pub grains: Vec<[f32; 4]>,
    /// For graphs 8-11: points (x, y in 0..1), the highlighted x range
    /// (-1 for none), and secondary traces drawn dimmer behind the main one.
    pub curve: Vec<[f32; 2]>,
    pub curve_hi: [f32; 2],
    pub extras: Vec<Vec<f32>>,
    /// What the app is, in small capitals ("RESONATOR").
    pub kicker: String,
    /// What it is doing right now (the model, mode or voice).
    pub title: String,
    /// The pad layer, for the chip in the header.
    pub layer: String,
    /// The app's own output as a trace, -1..1, left to right.
    pub trace: Vec<f32>,
    pub tag_left: String,
    pub tag_right: String,
    /// Up to four dials; `knob == 2` marks the focused one.
    pub dials: Vec<PlayDial>,
    pub footer: String,
    /// Output level 0..1 and its text.
    pub level: f32,
    pub level_text: String,
    /// The picture's own height in its coordinates (0 = the usual 160; its
    /// width is always 760), and whether the layout gives it more room.
    pub picture_height: u16,
    pub tall: bool,
    /// The picture's own width (0 = 760). A split screen (below) draws into
    /// 520 x 300, so a round thing stays round.
    pub picture_width: u16,
    /// Split layout: the picture on the left at its true shape, the four
    /// dials stacked down the right. For apps whose picture is round or
    /// square; a wide trace keeps the usual layout.
    pub split: bool,
    /// A button beside MENU on the Rove screen ("SHAPE 3 \u{25B8}"), empty for none. A tap calls `App::rove_action`.
    pub action: String,
    /// An app's own screen in place of the picture: RGBA pixels, width, height.
    pub screen: Option<(Vec<u8>, u32, u32)>,
    /// The picture is a touch surface (an XY instrument).
    pub surface: bool,
}

/// What a Rig asks of one CV lane: its shape, its speed against the clock,
/// where it goes and how far.
#[derive(Clone, Debug, PartialEq)]
pub struct CvLaneSpec {
    /// A CV Tools source name ("Sine", "Triangle", "S&H", "Smooth Random",
    /// "Follower", ...).
    pub shape: String,
    /// A CV Tools clock multiplier label ("/2", "x1", "x4", ...).
    pub clock: String,
    /// ModBus index of the target (an "App: Param" input).
    pub target: usize,
    /// Depth 0..1.
    pub level: f32,
    /// For a Follower: the AudioBus source to follow.
    pub follow: Option<usize>,
    /// For a From app lane: the ModBus source (another app's modulation output).
    pub from: Option<usize>,
    /// Runs the other way up (CV Tools' Invert).
    pub invert: bool,
}

/// Read-only native presentation of actual instrument state, not a second engine.
#[allow(dead_code)]
pub struct StudioExtra {
    pub kind: i32, pub title: String, pub subtitle: String, pub detail: String,
    pub labels: Vec<String>, pub values: Vec<String>, pub levels: Vec<f32>,
    pub wave: Vec<f32>, pub points: Vec<f32>, pub progress: f32, pub peak: f32,
}

/// A colour of a data-driven panel: `k` 0 none, 1 the theme's ink, 2 its
/// accent, 3 its paper, 4 the plain colour `rgb` (0xRRGGBB); `a` is the opacity.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Paint {
    pub k: u8,
    pub rgb: u32,
    pub a: f32,
}

/// One drawn rectangle of a data-driven panel (the Studio): position and size
/// in the panel's own units, optional text (`align` 0 left, 1 centre, 2 right).
#[derive(Clone, Default, Debug, PartialEq)]
pub struct DawCell {
    pub x: f32, pub y: f32, pub w: f32, pub h: f32,
    pub fill: Paint, pub line: Paint, pub text: String, pub ink: Paint,
    pub size: f32, pub align: u8, pub radius: f32,
}

/// A whole Studio frame: the cells, and the size of the surface they are laid on.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct DawExtra {
    pub cells: Vec<DawCell>,
    pub w: f32,
    pub h: f32,
}

/// One drawn item of the Loom sequencer panel (`kind` picks the look, see
/// `apps/loom/ui.rs`); positions are in the panel's 784x360 units.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct SeqItem {
    pub kind: u8, pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub tone: u8,
    pub text: String, pub v: f32, pub v2: f32, pub on: bool, pub sel: bool, pub rgb: u32,
}

/// A whole Loom frame.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct SeqExtra {
    pub items: Vec<SeqItem>,
    pub w: f32,
    pub h: f32,
}

pub struct ChopExtra {
    pub zoom_wave: Vec<f32>, pub wave_zoom: f32, pub wave_start: f32, pub source_seconds: f32,
    pub queued_pad:i32,pub ending:bool,
    pub sync:bool,pub fit_samples:bool,pub grid:i32,pub sample_beats:f32,pub backing_beats:f32,pub beat_position:f32,
    pub library_files: Vec<String>,pub library_ids:Vec<i32>,pub library_selected:i32,
    pub erase:String,pub loaded_backing:bool,pub backing_name:String,
    pub beat: bool,
    pub bpm: f32,
    pub beat_pattern: String,
    pub view: usize,
    pub pad: usize,
    pub bank: usize,
    pub banks: usize,
    pub count: usize,
    pub filename: String,
    pub status: String,
    pub names: Vec<String>,
    pub loaded: Vec<bool>,
    pub heads: Vec<f32>,
    pub wave: Vec<f32>,
    pub markers: Vec<f32>,
    pub seconds: f32,
    pub previewing: bool,
    pub preview_head: f32,
    pub armed: bool,
    pub recording: bool,
    pub looping: bool,
    pub loop_head: f32,
    pub rows: Vec<String>,
    pub values: Vec<String>,
    pub selected: usize,
}

/// Native Slint Rev2 panel: every control comes from the app's parameter rows.
#[allow(dead_code)]
pub struct Rev2Extra {
    pub name: String,
    pub source: String,
    pub status: String,
    pub sections: Vec<String>,
    pub section: usize,
    pub layer: usize,
    pub page: usize,
    pub pages: usize,
    pub sequence_page: usize,
    pub velocity_track: usize,
    pub selected: usize,
    pub labels: Vec<String>,
    pub values: Vec<String>,
    pub norms: Vec<f32>,
    pub keys: Vec<bool>,
    pub dirty: bool,
    pub comparing: bool,
    pub peak: f32,
}

/// An app that draws its whole screen itself (the Kids apps): the GUI
/// shows this picture full screen, with no menu column or chrome.
#[allow(dead_code)] // Slint GUI only
pub struct ScreenExtra {
    /// `width * height` RGBA pixels.
    pub frame_rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// A text grid panel -- see `GridPanel` in the Slint GUI. Used by
/// Ledger (the pattern), Mosaic (its step rows) and Squeeze (meters).
#[allow(dead_code)] // Slint GUI only
pub struct GridExtra {
    pub caption: String,
    pub title: String,
    /// Row-major cells, `col_x.len()` per row.
    pub cells: Vec<String>,
    /// Each column's x position, px.
    pub col_x: Vec<f32>,
    /// Row to highlight, or -1.
    pub highlight: i32,
    pub footer: String,
    /// A bar under the title (0..1), or negative for none.
    pub meter: f32,
}

/// The norns cartridge's screen and status -- see `NornsApp::slint_extra`.
#[allow(dead_code)] // Slint GUI only
pub struct NornsExtra {
    /// 128x64 RGBA: the script's screen, or the SELECT / PARAMS menus.
    pub frame_rgba: Vec<u8>,
    pub title: String,
    /// "SELECT", "PLAY" or "PARAMS".
    pub mode: String,
    pub status: String,
    pub peak: f32,
}

/// Retro's real per-frame telemetry -- see `RetroApp::slint_extra`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct RetroExtra {
    /// Every system Retro supports, in chip order.
    pub consoles: Vec<String>,
    pub loaded_name: String,
    pub rom_count: i32,
    pub console_name: String,
    pub rom_name: String,
    pub running: bool,
    pub menu_visible: bool,
    pub status: String,
    /// The active console's own real rendered frame dimensions --
    /// varies by console (and even by game), so the Slint side needs
    /// these to size its `Image` correctly rather than assuming a
    /// fixed resolution.
    pub frame_w: u32,
    pub frame_h: u32,
    /// The actual last rendered frame, raw RGBA8 bytes (`frame_w x
    /// frame_h x 4`), or empty when no game is loaded yet. Not
    /// resized/converted here -- the Slint side turns this straight
    /// into an `Image` since it's already in a format
    /// `slint::SharedPixelBuffer<Rgba8Pixel>` can consume directly.
    pub frame_rgba: Vec<u8>,
    /// The on-screen buttons of the full-screen game view: drawn at all, whether the game is paused, and per
    /// button its code (a pad 0..16 or a Retro touch code), label, rectangle (x, y, w, h interleaved, in 800x480
    /// panel pixels) and whether it is held.
    pub touch_visible: bool,
    pub paused: bool,
    pub touch_codes: Vec<i32>,
    pub touch_labels: Vec<String>,
    pub touch_rects: Vec<i32>,
    pub touch_down: Vec<bool>,
}

/// Visualizer's real analysis/scene telemetry -- see
/// `VisualizerApp::slint_extra`. `mode_kind`/`spectrum`/`waveform`/
/// `peak_level`/`rms_level`/`pitch_name` mirror `AnalyzerExtra`
/// exactly (Visualizer wraps `AnalyzerApp` verbatim for these), only
/// populated when `scene_kind == 0`; otherwise the Boxer/Car fields
/// (`bass_level`/`treble_level`/`beat_pulse`/`car_x`) drive the scene.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct VisualizerExtra {
    pub mode_kind: u32,
    pub mode_name: String,
    pub spectrum: Vec<f32>,
    pub waveform: CurveSegments,
    pub peak_level: f32,
    pub rms_level: f32,
    pub pitch_name: String,
    pub scene_kind: u32,
    pub scene_name: String,
    pub bass_level: f32,
    pub treble_level: f32,
    pub beat_pulse: f32,
    pub car_x: f32,
    /// Which side the Cat scene's raised paw is swung to -- flips on
    /// every beat onset, see `VisualizerApp::cat_paw_left`.
    pub cat_paw_left: bool,
    pub monitor_on: bool,
}

/// Sample Drum's real per-channel telemetry -- see
/// `SampleDrumApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct SampleDrumExtra {
    pub channel: usize,
    pub sample_name: String,
    pub num_slices: usize,
    /// Which slice the *next* trigger will play (FWD/BKW stepping).
    pub step_index: usize,
    /// The real live output waveform, downsampled once per audio
    /// block.
    pub waveform: Vec<f32>,
    /// The source sample's own waveform (not the live output), peak-
    /// downsampled for display -- see `SampleDrumApp::
    /// source_waveform_and_slices`. Empty when no sample is assigned.
    pub source_waveform: Vec<f32>,
    /// This channel's slice cut points as `(lower, upper)` fractions
    /// (0..1 of the whole sample) -- one entry per slice, already
    /// zero-crossing-snapped if that slicing mode is on. Exactly one
    /// entry, spanning Start..End, when slicing is off.
    pub slice_bounds: Vec<(f32, f32)>,
}

/// Tonestack's real post-chain telemetry -- see
/// `TonestackApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct TonestackExtra {
    pub voicing_name: String,
    /// The real post-chain output waveform, downsampled once per
    /// audio block.
    pub waveform: Vec<f32>,
    pub output_peak: f32,
    pub gate_closed: bool,
}

// Read only by the Slint GUI (examples/slint_home_live.rs), which the
// framebuffer binary doesn't build -- hence the allow.
#[allow(dead_code)]
/// One block of Oracle's live signal graph, already laid out in the
/// side panel's own pixel space -- see `OracleApp::slint_extra`.
pub struct OracleNode {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: String,
    /// Real per-block output activity, 0..1.
    pub activity: f32,
    /// Per-voice block (instrument patches) vs. shared/global block.
    pub voice: bool,
}

// Read only by the Slint GUI (examples/slint_home_live.rs), which the
// framebuffer binary doesn't build -- hence the allow.
#[allow(dead_code)]
/// Oracle's live patch telemetry -- see `OracleApp::slint_extra`.
pub struct OracleExtra {
    pub patch_name: String,
    pub kind_label: String,
    /// 0 = signal graph, 1 = snapshot grid, 2 = AI thinking /
    /// transcribing, 3 = the AI's explanation text, 4 = listening.
    pub mode: u8,
    pub nodes: Vec<OracleNode>,
    /// Graph wiring as line segments, forward edges first; the first
    /// `forward_edges` segments are forward, the rest feedback.
    pub edges: CurveSegments,
    pub forward_edges: usize,
    /// Real output scope (oldest first), -1..1.
    pub scope: Vec<f32>,
    /// Per snapshot pad: 0 empty, 1 stored, 2 morph A, 3 morph B.
    pub snaps: [u8; 16],
    /// Morph position when two snapshots are being morphed.
    pub morph: Option<f32>,
    pub info: String,
    pub status: String,
    pub unstable: bool,
    pub explain: String,
    pub thinking: String,
    /// Live voice-input level while listening, 0..1.
    pub mic_level: f32,
}

// Read only by the Slint GUI (examples/slint_home_live.rs), which the
// framebuffer binary doesn't build -- hence the allow.
#[allow(dead_code)]
/// Pulsar's live pattern state -- see `PulsarApp::slint_extra`.
pub struct PulsarExtra {
    pub genre_name: String,
    pub bpm: f32,
    pub slot: usize,
    pub playing_slot: Option<usize>,
    /// Per slot A-H: holds a pattern.
    pub slot_filled: [bool; 8],
    pub in_fill: bool,
    pub bar: usize,
    pub bars: usize,
    pub pad_mode: String,
    pub record: bool,
    pub lane_names: [&'static str; 8],
    pub lane: usize,
    pub lane_locked: [bool; 8],
    pub lane_muted: [bool; 8],
    pub lane_flash: [f32; 8],
    /// 8 lanes x 16 steps of the bar in view, row-major: velocity
    /// 0..1 (0 = no hit).
    pub cell_vel: Vec<f32>,
    /// Same layout: 0 plain, 1 chance < 100 %, 2 roll/ratchet.
    pub cell_mark: Vec<i32>,
    /// Column of the playhead within the bar in view, if it's there.
    pub playhead: Option<usize>,
    /// Step-edit cursor (lane, column) when the pads are in Steps mode.
    pub cursor: Option<(usize, usize)>,
    pub swing_pct: f32,
    pub peak: f32,
    pub status: String,
}

// Read only by the Slint GUI (examples/slint_home_live.rs), which the
// framebuffer binary doesn't build -- hence the allow.
#[allow(dead_code)]
/// Tinkertone's live state -- see `TinkertoneApp::panel_extra`.
pub struct TinkertoneExtra {
    /// 37 melody keys, held or not.
    pub keys_held: Vec<bool>,
    /// First key of the 16-pad window.
    pub window: usize,
    pub bass_layer: bool,
    /// Bass key held / sounding (0..15), or -1.
    pub bass_held: i32,
    pub bass_sounding: i32,
    pub preset: usize,
    pub preset_tones: Vec<String>,
    pub vibrato: bool,
    pub sustain: bool,
    pub rhythm: usize,
    pub tempo: f32,
    pub playing: bool,
    pub synchro: bool,
    pub fill: bool,
    /// "Manual", "Auto" or "My Line".
    pub bass_mode: String,
    /// Recording your own line.
    pub line_rec: bool,
    /// Your line, one entry per step: bass key, -1 hold, -2 rest.
    pub line: Vec<i32>,
    /// Step of the line playing now, or -1.
    pub line_pos: i32,
    pub chord: String,
    pub step: usize,
    pub steps: usize,
    pub steps_per_beat: usize,
    pub bar: usize,
    pub drum_flash: Vec<f32>,
    pub volume: f32,
    pub accomp: f32,
    pub peak: f32,
}

/// Settings' live color-wheel state -- see `SettingsApp::slint_extra`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct ThemeExtra {
    pub section: usize,
    pub detail: String,
    pub value: String,
    pub help: String,
    pub output: String,
    pub input: String,
    pub device_count: usize,
    /// True while the wheel/Hue/Saturation/Brightness rows are
    /// editing the background instead of the accent.
    pub editing_background: bool,
    pub hue: f32,
    pub saturation: f32,
    pub brightness: f32,
    /// The currently-edited color's marker position on the wheel,
    /// pixels offset from its center (see `ThemeColor::wheel_marker`).
    pub marker_x: f32,
    pub marker_y: f32,
    pub accent_rgb: (u8, u8, u8),
    pub background_rgb: (u8, u8, u8),
}

/// Magnito's real hysteresis-loop XY trace + tape-character state --
/// see `MagnitoApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct MagnitoExtra {
    /// Real connected-line-segment geometry (see `polyline_segments`-
    /// style construction) of the (input, output) XY trace across the
    /// hysteresis follower -- a straight diagonal = no coloration, a
    /// fattened/tilted S-curve = real saturation, visible splitting
    /// between the rising/falling halves = the genuine memory effect.
    pub loop_trace: CurveSegments,
    pub bias: f32,
    pub unlimited: bool,
    /// Real connected-line-segment geometry of the combined Wow+
    /// Flutter modulation depth over time.
    pub wobble_trace: CurveSegments,
    pub wow_flutter_depth: f32,
    pub hiss_level: f32,
    pub wear: f32,
    pub dropout_active: bool,
    pub output_peak: f32,
}

/// CV Out's real 32-channel output state -- see
/// `CvOutApp::slint_extra`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct CvOutExtra {
    pub midi_channel: u32,
    /// Each channel's real combined output (manual offset + external
    /// modulation), 0..1 -- the same value actually sent as a MIDI CC. Only the outputs in use are listed.
    pub levels: Vec<f32>,
    /// The output number (1..=32) of each entry in `levels`.
    pub numbers: Vec<u32>,
}

/// One project in the Projects app's list.
#[derive(Default, Clone)]
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct ProjectRowExtra {
    pub name: String,
    /// "STUDIO", "FOLDER" or "FILE"; `kind_id` is 0, 1, 2.
    pub kind: String,
    pub kind_id: i32,
    pub date: String,
    pub info: String,
    pub selected: bool,
}

/// One key of the on-screen keyboard as the Projects panel draws it (geometry is a fraction of the key area).
#[derive(Default, Clone)]
#[allow(dead_code)]
pub struct ProjectKeyExtra {
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub focus: bool,
    pub kind: i32,
    pub on: bool,
}

/// Everything Projects' panel shows -- see `ProjectsApp::slint_extra` (src/apps/projects.rs).
#[derive(Default, Clone)]
#[allow(dead_code)]
pub struct ProjectsExtra {
    pub path: String,
    pub count: i32,
    /// Index of the first listed row and of the chosen one, in the whole list; `visible` rows fit the panel.
    pub first: i32,
    pub selected: i32,
    pub visible: i32,
    pub rows: Vec<ProjectRowExtra>,
    pub d_title: String,
    pub d_kind: String,
    pub d_kind_id: i32,
    pub d_labels: Vec<String>,
    pub d_values: Vec<String>,
    pub has_sel: bool,
    pub can_open: bool,
    /// 0 browsing, 1 asking before a delete, 2 naming (the keyboard).
    pub mode: i32,
    /// The action the hardware cursor is on (-1 none).
    pub focus: i32,
    pub note: String,
    pub session: String,
    pub can_session: bool,
    pub kb_title: String,
    pub kb_text: String,
    pub kb_keys: Vec<ProjectKeyExtra>,
}

/// The real mixer-strip state -- see `MixerApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct MixerExtra {
    pub master: f32,
    pub master_db: String,
    /// Per channel: its level in dB text, whether it is muted, whether it is the solo.
    pub dbs: Vec<String>,
    pub muted: Vec<bool>,
    pub solo: Vec<bool>,
    /// Per channel: MONITOR label ("FX ONLY" / "DIRECT" while an effect reads the app, else empty) and HEAR label ("PROCESSED" / "DRY" / "BOTH" while the app reads a source, else empty). See docs/AUDIO_PATHS.md.
    pub monitor: Vec<String>,
    pub hear: Vec<String>,
    /// The chosen strip, or -1 for the master.
    pub selected: i32,
    /// Per channel: armed to record into the Studio; whether the Studio is recording.
    pub armed: Vec<bool>,
    pub studio_recording: bool,
    /// One entry per channel: `(name, fader level 0..1.5, live peak
    /// amplitude this block 0..~1.5)`.
    pub channels: Vec<(String, f32, f32)>,
}

/// Warps' real carrier/modulator/output traces + vocoder band levels
/// -- see `WarpsApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct WarpsExtra {
    pub algorithm_name: String,
    pub next_algorithm_name: Option<String>,
    pub crossfade_frac: f32,
    pub is_vocoder: bool,
    pub vocoder_frozen: bool,
    pub osc_enabled: bool,
    pub osc_waveform_name: String,
    /// Real connected-line-segment geometry (see `polyline_segments`)
    /// for each trace.
    pub carrier_trace: CurveSegments,
    pub modulator_trace: CurveSegments,
    pub output_trace: CurveSegments,
    pub vocoder_band_levels: [f32; 12],
}

/// Nautilus' real 8-line delay network + mode/Chroma/Sonar state --
/// see `NautilusApp::output_visual`. Flattened out of its native
/// `[T; 8]`-per-field shape (Slint has no array-of-struct property
/// type).
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct NautilusExtra {
    pub delay_mode_name: String,
    pub delay_mode_index: usize,
    pub feedback_mode_name: String,
    pub feedback_mode_index: usize,
    pub chroma_name: String,
    pub chroma_index: usize,
    pub frozen: bool,
    pub sensors: usize,
    pub reversal_count: usize,
    pub line_delay_ms: [f32; 8],
    pub line_pulse: [bool; 8],
    pub line_level: [f32; 8],
    pub line_active: [bool; 8],
    pub sonar_gate: bool,
    pub sonar_cv: f32,
    pub feedback_amount: f32,
}

/// StarLab's real oscilloscope + texture/LFO/tank-energy state -- see
/// `StarlabApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct StarlabExtra {
    pub waveform: CurveSegments,
    pub texture_name: String,
    pub texture_index: usize,
    pub infinite: bool,
    pub karplus_mode: bool,
    pub lfo_phase: f32,
    pub lfo_value: f32,
    pub tank_energy: f32,
}

/// Rainmaker's real 16-tap timing map -- see
/// `RainmakerApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct RainmakerExtra {
    pub groove_name: String,
    pub groove_amount: f32,
    pub grid_label: String,
    pub beats_spanned: f32,
    /// One entry per tap: `(time_fraction 0..1, level 0..1, pan
    /// -1..1, muted)`.
    pub taps: Vec<(f32, f32, f32, bool)>,
}

/// Turing Machine's real 16-bit shift register + Locks-derived lock
/// state -- see `TuringMachineApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct TuringMachineExtra {
    pub bits: [bool; 16],
    pub active_len: usize,
    pub write_index: usize,
    pub pulse: bool,
    pub cv: f32,
    pub keep_probability: f32,
    pub inverted_feedback: bool,
    pub double_locked: bool,
    pub exp_gate: bool,
    pub volts_cv: f32,
}

/// Natural Gate's real per-channel envelope trace + gate-open/hit
/// state -- see `NaturalGateApp::output_visual`. Flattened out of its
/// native `[ChannelVisual; 2]` shape (Slint has no array-of-struct
/// property type) into two explicit channel slots.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct NaturalGateExtra {
    /// Real connected-line-segment geometry (see `polyline_segments`)
    /// of each channel's envelope history.
    pub ch1_trace: CurveSegments,
    pub ch1_now: f32,
    pub ch1_open: f32,
    pub ch1_hit: bool,
    pub ch2_trace: CurveSegments,
    pub ch2_now: f32,
    pub ch2_open: f32,
    pub ch2_hit: bool,
}

/// Queen of Pentacles' real chaotic-map trajectory + live CV/Gate/
/// Delta output state -- see `QueenOfPentaclesApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct QueenOfPentaclesExtra {
    pub map_name: String,
    pub r: f32,
    pub frozen: bool,
    /// Real connected-line-segment geometry (see `polyline_segments`)
    /// of the map's raw value over its last `HISTORY_LEN` internal
    /// clock ticks.
    pub trajectory: CurveSegments,
    pub cv: f32,
    pub smooth_cv: f32,
    pub gate: bool,
    pub gate_mode_name: String,
    pub delta: f32,
    pub threshold: f32,
    pub bipolar: bool,
}

/// Umbra's real category badge + oscilloscope + per-algorithm
/// parameter meters -- see `BlackHoleApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct BlackHoleExtra {
    pub algorithm_name: String,
    pub category_name: String,
    /// Index into a fixed 9-entry category-color palette (see
    /// `algo_category`) the Slint side owns.
    pub category_index: usize,
    pub clip: bool,
    /// Real connected-line-segment geometry (see `polyline_segments`)
    /// of this block's actual processed output.
    pub waveform: CurveSegments,
    /// This algorithm's real per-slot parameter labels/raw values
    /// (0..1) and whether the manual flags that slot as one that "may
    /// increase output level radically".
    pub param_labels: [String; 3],
    pub param_values: [f32; 3],
    pub param_bold: [bool; 3],
}

/// Beads' real "grain cloud" -- see `BeadsApp::output_visual`. A
/// scrolling snapshot of the live capture buffer, with each currently
/// active grain plotted at its real read position within it, sized/
/// glowing by its real current envelope amplitude.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct BeadsExtra {
    pub mode_name: String,
    pub frozen: bool,
    pub is_delay_mode: bool,
    /// Real connected-line-segment geometry (see `polyline_segments`)
    /// of the capture-buffer snapshot.
    pub waveform: CurveSegments,
    /// One entry per currently active grain: `(position fraction
    /// 0..1 across the waveform above, envelope amplitude 0..1)`.
    pub grain_dots: Vec<(f32, f32)>,
}

/// SYLPH's panel: the lyric line, the note roll, and the vowel chart.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct SylphExtra {
    pub title: String,
    pub lyrics: Vec<String>,
    pub cur: i32,
    pub note_x: Vec<f32>,
    pub note_y: Vec<f32>,
    pub note_w: Vec<f32>,
    pub cur_note: i32,
    pub playhead: f32,
    pub f1: f32,
    pub f2: f32,
    pub level: f32,
    pub phoneme: String,
    pub pitch: String,
    pub line: String,
}

/// Clouds' real output monitor -- see `CloudsApp::output_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct CloudsExtra {
    pub playback_mode: usize,
    pub playback_mode_name: String,
    pub frozen: bool,
    /// Real connected-line-segment geometry (see `polyline_segments`)
    /// of the granular output's scrolling monitor history.
    pub waveform: CurveSegments,
}

/// Sequencer's real on-screen 4x4 step grid for the currently-browsed
/// track -- see `SequencerApp::step_grid_visual`. Separate from the
/// *physical* pad lighting (`App::grid_led_overlay`, always active
/// regardless of which app is on screen); this is the same real
/// step/playhead/focus state, just also shown on the screen itself,
/// matching what the real embedded_graphics `draw()` does.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct SequencerExtra {
    pub header: String,
    /// One entry per step (16, row-major): `(active, trimmed,
    /// is_playhead, is_focused, label)`.
    pub steps: Vec<(bool, bool, bool, bool, String)>,
    /// Which of the pattern bank's slots is currently live (see
    /// `Selection::Pattern`/`switch_pattern`) -- drives the pattern
    /// strip's highlight.
    pub current_pattern: usize,
    pub num_patterns: usize,
    pub song_mode: bool,
    /// Which song slot is currently playing -- meaningless while
    /// `song_mode` is off.
    pub song_pos: usize,
    pub song_length: usize,
    /// One entry per song slot: `(pattern index, repeat count)`.
    pub song_slots: Vec<(usize, usize)>,
    pub pad_perform: bool,
    /// Which pad a grid press most recently focused, for the pad
    /// bank's own highlight -- meaningless while `pad_perform` is off.
    pub last_touched_pad: usize,
    /// One entry per pad (16): whether it currently resolves to a
    /// real sample.
    pub pad_loaded: Vec<bool>,
}

/// One of the four dials on a play view. `knob` says which encoder
/// turns it right now (0 = neither), so the screen can badge it.
#[derive(Default, Clone)]
pub struct PlayDial {
    pub label: String,
    pub value: String,
    pub norm: f32,
    pub knob: u8,
}

/// The shared play column (play_kit.rs): what the pads, knobs and
/// expression surfaces are doing, in place of the parameter list.
#[derive(Default, Clone)]
pub struct PlayColumn {
    pub layer: String,
    pub dials: Vec<PlayDial>,
    /// The control knob 2 turns when it isn't one of the dials.
    pub knob2_extra: String,
    /// Physical pad order (row 0 on top), like `Input::grid`.
    pub pad_labels: Vec<String>,
    /// 0 off, 1 marked, 2 available, 3 lit, 4 held.
    pub pad_state: Vec<i32>,
    pub stick: [f32; 2],
    pub stick_label: String,
    pub hands: [f32; 2],
    pub hand_labels: [String; 2],
    pub line: String,
    pub status: String,
    /// The ASSIGN sheet's model, present only while the sheet is open.
    pub assign: Option<Box<assign::AssignView>>,
}


/// The words on the hint line. One table, so the same control is always
/// named the same way and the lines can be checked against each other.
pub mod hints {
    /// Launcher (and anything that lays apps out in a grid).
    pub const HOME: &str = "\u{2191}\u{2193}\u{25C0}\u{25B6} BROWSE \u{B7} SELECT OPEN";
    /// Any ordinary parameter list.
    pub const LIST: &str = "\u{2191}\u{2193} ROW \u{B7} L1 PAGE \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT OPEN";
    /// A play app's full menu: same as a list, plus the way back.
    pub const MENU_OF_PLAY_APP: &str = "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT OPEN \u{B7} R1 PLAY VIEW";
    const CONTROLS: &str = "PAD PICKS A DIAL \u{B7} WIGGLE STICK OR HAND TO BIND \u{B7} \u{25C0}\u{25B6} CHANGE \u{B7} R1 MENU";
    const PLAYING: &str = "L1 + STICK SETS DIAL \u{B7} \u{25C0}\u{25B6} CHANGE \u{B7} R1 MENU";

    /// The play view's line, by pad layer label.
    pub fn play(layer: &str) -> &'static str {
        if layer.eq_ignore_ascii_case("CONTROLS") { CONTROLS } else { PLAYING }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn every_hint_fits_one_line_of_the_screen() {
            // 640 px at the shell's 12 px mono face is about 80 characters.
            for h in [HOME, LIST, MENU_OF_PLAY_APP, CONTROLS, PLAYING] {
                assert!(h.chars().count() <= 80, "{h:?} is {} characters", h.chars().count());
            }
        }

        #[test]
        fn the_play_view_names_the_way_to_the_menu_and_the_menu_the_way_back() {
            assert!(PLAYING.contains("R1 MENU") && CONTROLS.contains("R1 MENU"));
            assert!(MENU_OF_PLAY_APP.contains("R1 PLAY VIEW"));
        }
    }
}

/// The Controller app's live view of the connected game controller.
#[derive(Default)]
#[allow(dead_code)] // read only by the Slint renderer
pub struct ControllerExtra {
    pub name: String,
    pub connected: bool,
    pub map: String,
    /// The action being learned, or empty.
    pub learning: String,
    /// In controller_map::BUTTON_NAMES / AXIS_NAMES order.
    pub buttons: Vec<bool>,
    pub axes: Vec<f32>,
    pub status: String,
    /// The device diagram page (Controller > Controls), when it is open.
    pub controls: Option<ControlsView>,
}

/// One control of the device on the Controls page. Geometry is a fraction of the diagram.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
#[derive(Clone, Default, Debug, PartialEq)]
pub struct ControlCellView {
    pub label: String,
    pub bound: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub sel: bool,
    /// Not used in the current map (shown dimmed).
    pub dim: bool,
}

#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
#[derive(Clone, Default, Debug, PartialEq)]
pub struct ControlsView {
    pub cells: Vec<ControlCellView>,
    pub detail: String,
    pub unbound: String,
    pub legend: String,
}

#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct PlaitsExtra {
    pub engine_name: String,
    pub engine_bank: usize,
    pub engine_led: usize,
    pub analyzer_kind: u32,
    pub analyzer_name: String,
    pub spectrum: Vec<f32>,
    /// Real connected-line-segment geometry (see `polyline_segments`)
    /// -- not raw samples, so the oscilloscope draws a genuine curve
    /// instead of a bar chart.
    pub waveform: CurveSegments,
    pub peak_level: f32,
    pub rms_level: f32,
    pub pitch_name: String,
}

/// The standalone Analyzer app's own real mode-switching panel --
/// same shape as `PlaitsExtra`'s analyzer half, without the
/// engine-selection dots Plaits alone has.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct AnalyzerExtra {
    pub analyzer_kind: u32,
    pub analyzer_name: String,
    pub spectrum: Vec<f32>,
    pub waveform: CurveSegments,
    pub peak_level: f32,
    pub rms_level: f32,
    pub pitch_name: String,
}

/// One curve's real connected-line-segment geometry -- see
/// `polyline_segments`.
#[derive(Default)]
pub struct CurveSegments {
    pub mid_x: Vec<f32>,
    pub mid_y: Vec<f32>,
    pub length: Vec<f32>,
    pub angle_deg: Vec<f32>,
}

/// Voltage's real 2x2 panel grid -- see `VoltageApp::voltage_panels`.
/// Pre-converted to real line-segment geometry (see
/// `polyline_segments`) rather than raw samples, so the live screen
/// draws genuine connected curves instead of a bar chart.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct VoltageExtra {
    /// The loaded preset, "07 Neon Arp", with " *" once edited.
    pub preset: String,
    pub oscillator: CurveSegments,
    pub filter: CurveSegments,
    pub filter_cutoff_frac: f32,
    pub filter_swept_frac: Option<f32>,
    pub amp_env: CurveSegments,
    pub lfo: CurveSegments,
}

/// Madness's real orbiting-dots clock face -- see `MadnessApp::
/// shape_visual`. Anemone used to share this exact struct too (both
/// have the same underlying shape: outer trigger-reference dots on a
/// fixed ring, inner note dots each drifting on their own ring), but
/// now has its own dedicated `BloomVisual` for its botanical styling
/// -- see that struct's doc comment for why.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct ShapeVisual {
    pub shape_index: usize,
    pub running: bool,
    /// `(x, y)` in -1..1 (center-relative, ring radius = 1), `active`,
    /// `lit` (just fired) -- one entry per outer trigger dot.
    pub outer: Vec<(f32, f32, bool, bool)>,
    /// `(x, y)` in -1..1, `lit` -- one entry per inner note dot. For
    /// Anemone, ordered innermost-to-outermost (an open spiral); for
    /// Madness, all on the same ring in sequence (see `closed`).
    pub inner: Vec<(f32, f32, bool)>,
    /// Whether `inner`'s connecting line should also close the loop
    /// (last dot back to the first) -- Madness's notes form a closed
    /// polygon on one ring; Anemone's don't (each is on its own ring).
    pub closed: bool,
}

/// Anemone's own dedicated visual -- distinct from the shared
/// `ShapeVisual` (still used by Madness) so Anemone can carry its own
/// botanical styling (a rose-to-gold petal gradient by ring, plus its
/// current Pattern name) without changing Madness's look.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct BloomVisual {
    pub shape_index: usize,
    pub running: bool,
    pub pattern_name: String,
    /// `(x, y)` in -1..1 (center-relative, ring radius = 1), `active`,
    /// `lit` (just fired) -- one entry per outer trigger dot.
    pub outer: Vec<(f32, f32, bool, bool)>,
    /// `(x, y)` in -1..1, `lit`, `frac` (0 innermost/lowest note, 1
    /// outermost/highest -- the same ring fraction the petal color
    /// gradient is keyed to) -- one entry per inner note dot, ordered
    /// innermost to outermost.
    pub inner: Vec<(f32, f32, bool, f32)>,
}

/// Nebula's real gravity-well particle sim -- see
/// `NebulaApp::arena_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct NebulaExtra {
    /// `(x, y)` in -1..1, `active`, `lit` (just fired) -- one entry
    /// per gravity well.
    pub wells: Vec<(f32, f32, bool, bool)>,
    /// `(x, y)` in -1..1, `brightness` 0..1 (scaled from real speed)
    /// -- one entry per live particle.
    pub particles: Vec<(f32, f32, f32)>,
}

/// Pam's real CV monitor scope for the currently-browsed channel --
/// see `PamsApp::channel_monitor`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct PamsExtra {
    pub channel_index: usize,
    /// -1..1, oldest first.
    pub history: Vec<f32>,
    pub value: f32,
}

/// Singularity's real chaotic orbiting point -- see
/// `SingularityApp::orbit_visual`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct OrbitExtra {
    pub x: f32,
    pub y: f32,
    pub value: f32,
}

/// Prism's real tap-time/rate map -- see `PrismApp::tap_map`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct PrismExtra {
    /// `(x_frac, height_frac)` per tap/tick, both 0..1.
    pub ticks: Vec<(f32, f32)>,
    pub caption: String,
}

/// Cascade's real FM operator-routing graph -- see
/// `CascadeApp::operator_graph`.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct CascadeExtra {
    pub algorithm_name: String,
    /// Whether each operator (fixed at 6, see `NUM_OPS`) is a carrier
    /// (summed into the audible output) or a pure modulator.
    pub carriers: Vec<bool>,
    /// `(from_op, to_op)` pairs -- a modulator routed into another
    /// operator, same connections the real operator graph draws.
    pub connections: Vec<(usize, usize)>,
    pub feedback_op: usize,
    /// Real straight-line segment geometry for each entry in
    /// `connections`, one segment per connection (see
    /// `polyline_segments`) -- computed here in Rust, against the same
    /// operator-box layout the Slint side draws, so the line always
    /// hits true box centers instead of an L-shaped bounding-box
    /// outline.
    pub connection_lines: CurveSegments,
}

/// Center of operator box `op` in Cascade's 3-column x 2-row grid, as
/// laid out on the Slint side (origin 20px/10px, 70x26px boxes on a
/// 90x60px cell grid). Operators are arranged in a serpentine
/// (boustrophedon) order -- 0,1,2 left-to-right on top, then 5,4,3
/// left-to-right on bottom -- rather than a plain row-major grid, so
/// that a chain of consecutive operator indices (the common case,
/// e.g. the "Stack" algorithm's 5->4->3->2->1->0) always connects
/// adjacent boxes instead of jumping diagonally across the grid.
#[allow(dead_code)] // not used by the main binary
fn cascade_op_center(op: usize) -> (f32, f32) {
    let row = (op / 3) as f32;
    let col = if op < 3 { (op % 3) as f32 } else { (5 - op) as f32 };
    (20.0 + col * 90.0 + 35.0, 10.0 + row * 60.0 + 13.0)
}

#[allow(dead_code)] // not used by the main binary
pub fn cascade_connection_lines(connections: &[(usize, usize)]) -> CurveSegments {
    let mut mid_x = Vec::with_capacity(connections.len());
    let mut mid_y = Vec::with_capacity(connections.len());
    let mut length = Vec::with_capacity(connections.len());
    let mut angle_deg = Vec::with_capacity(connections.len());
    for &(from, to) in connections {
        let (x0, y0) = cascade_op_center(from);
        let (x1, y1) = cascade_op_center(to);
        let dx = x1 - x0;
        let dy = y1 - y0;
        mid_x.push((x0 + x1) / 2.0);
        mid_y.push((y0 + y1) / 2.0);
        length.push((dx * dx + dy * dy).sqrt().max(0.5));
        angle_deg.push(dy.atan2(dx).to_degrees());
    }
    CurveSegments { mid_x, mid_y, length, angle_deg }
}

/// Bounded live telemetry for the independently installed collection apps.
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct CollectionExtra {
    pub library_files:Vec<String>,pub library_ids:Vec<i32>,pub library_selected:i32,pub has_library:bool,pub library_previewing:bool,
    pub visual_lines:Vec<f32>,
    pub terrain:Vec<f32>,
    pub controls:Vec<f32>,pub buffer:Vec<f32>,pub tracks:Vec<f32>,pub voice_phases:Vec<f32>,pub notes:Vec<f32>,pub genes:Vec<f32>,
    pub files:Vec<String>,pub source_names:Vec<String>,pub reference:String,pub instrument:String,pub frozen:bool,pub alternate:bool,
    pub kind: i32, pub status: String, pub wave: Vec<f32>, pub spectrum: Vec<f32>,
    pub levels: Vec<f32>, pub peak: f32, pub rms: f32, pub phase: f32,
    pub duration: f32, pub step: i32, pub pads: Vec<bool>, pub recording: bool,
    pub playing: bool, pub source: String, pub hint: String,
}

#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
#[derive(Clone,Debug)]
pub struct PortalExtra {pub sources:Vec<String>,pub targets:Vec<String>,pub amounts:Vec<f32>,pub enabled:Vec<bool>,pub levels:Vec<f32>,pub selected:i32,pub active:bool,pub status:String}

#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct VectorFilterExtra {pub xyz:Vec<f32>,pub wave:Vec<f32>,pub source:String,pub mode:String,pub enabled:bool}

/// One row of Vector Filter's menu. `kind`: 0 source (value, < >), 1 bar (value, slim bar, - +), 2 filter-type chips,
/// 3 on / bypass chips. `norm` fills the dial and bar, `default_norm` marks the bar's default, `warn` is the amber state
/// (no source, bypassed), `choice` is the lit chip.
#[derive(Default, Clone)]
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct VfMenuRow {
    pub label: String,
    pub value: String,
    pub kind: i32,
    pub norm: f32,
    pub default_norm: f32,
    pub warn: bool,
    pub choice: i32,
}

/// Everything Vector Filter's menu panel shows -- see `VectorFilterApp::menu_extra`.
#[derive(Default, Clone)]
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct VfMenuExtra {
    pub kicker: String,
    pub title: String,
    pub level: f32,
    pub level_text: String,
    pub selected: i32,
    pub rows: Vec<VfMenuRow>,
    pub help: String,
    pub hint: String,
}

/// One dial of Tessera's panel; `on` is false for an empty slot of the twelve.
#[derive(Default, Clone)]
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct TesseraDial {
    pub label: String,
    pub value: String,
    pub norm: f32,
    pub default_norm: f32,
    pub on: bool,
    pub stepped: bool,
}

/// One dial card of a `SzykExtra` panel.
#[derive(Default, Clone)]
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct SzykDial {
    pub label: String,
    /// The `instrument_settings` label this dial turns (a drag on it steps that setting, a double tap resets
    /// it); empty for a card that only shows a reading.
    pub setting: String,
    pub value: String,
    pub unit: String,
    pub norm: f32,
    /// The card in the accent: the control the stick or knob is on.
    pub lit: bool,
}

/// The panel of Membrane, Murmur, Bent and Graft (`apps/szyk_kit.rs` builds it): every field is the app's real
/// state. `kind` picks the picture (0 Membrane, 1 Murmur, 2 Bent, 3 Graft; 4 Plate, 5 Throat, 6 Flock, 7 Kepler,
/// 8 Strange, 9 Monsoon, 10 Biome, 11 Tank, 12 Gearbox, 13 Terrain, 14 Conductor, 15 Duet, 16 Gesture, 17 Contour, 18 Compare, 19 Sweep, 20 Patina, which share flavour_glass_scene.slint); what `paths`, `values` and `labels`
/// hold is listed at the top of that picture's .slint file.
#[derive(Default, Clone)]
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct SzykExtra {
    pub kind: u8,
    pub title: String,
    pub kicker: String,
    pub status: String,
    pub status_on: bool,
    pub level: f32,
    pub level_text: String,
    pub dials: Vec<SzykDial>,
    /// Path commands in the picture's own 520 x 352 units.
    pub paths: Vec<String>,
    pub pads: Vec<f32>,
    pub values: Vec<f32>,
    pub labels: Vec<String>,
    pub hint: String,
    /// The app has a menu behind this screen (shows the MENU button).
    pub menu: bool,
}

/// Tessera's panel (`apps/tessera/nav.rs`): every field is the app's real state.
#[derive(Default, Clone)]
#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct TesseraExtra {
    pub patch: String,
    pub patch_sub: String,
    pub edited: bool,
    pub fav: bool,
    pub can_fav: bool,
    pub level: f32,
    pub level_text: String,
    pub tabs: Vec<String>,
    pub tab: i32,
    pub layer: i32,
    pub layer_text: String,
    pub chips: Vec<String>,
    pub chip: i32,
    pub pager: String,
    pub dials: Vec<TesseraDial>,
    pub pads: String,
    pub hint: String,
    pub voices: String,
}

#[allow(dead_code)] // read by the Slint front end (examples/), not by this binary
pub struct ForgeExtra{pub wave:Vec<f32>,pub starts:Vec<f32>,pub ends:Vec<f32>,pub labels:Vec<String>,pub levels:Vec<f32>,pub name:String,pub status:String,pub mode:String,pub source:String,pub selected:i32,pub busy:bool,pub recording:bool,pub duration:f32}

/// Atlas's panel in the Slint GUI -- see `AtlasPanel`.
#[allow(dead_code)] // Slint GUI only
pub struct AtlasExtra {
    pub name: String,
    pub category: String,
    pub description: String,
    pub index: String,
    pub macro_names: Vec<String>,
    pub macro_values: Vec<f32>,
    pub macro_used: Vec<bool>,
    pub morph: f32,
    pub states: usize,
    pub morph_label: String,
    /// 1 = spectrum bars, 0 = scope trace.
    pub spectrum_view: bool,
    pub spectrum: Vec<f32>,
    pub scope: Vec<f32>,
    pub voices: String,
    pub load: f32,
    pub depth: String,
    pub status: String,
}

/// The shared services an app is built from: buses, settings, devices.
///
/// Type-erased on purpose, so a new service (a new bus, a new device
/// manager) can be added without touching any app's constructor and an
/// app asks only for what it uses -- `ctx.get::<ModBus>()` for a service
/// there is one of, `ctx.named::<AtomicF32>("sensitivity")` for shared
/// values that share a type. See `registry::Registry` for what the OS
/// provides, and each app's `create` for what it takes.
#[derive(Default, Clone)]
pub struct AppContext {
    typed: std::collections::HashMap<std::any::TypeId, std::sync::Arc<dyn std::any::Any + Send + Sync>>,
    named: std::collections::HashMap<String, std::sync::Arc<dyn std::any::Any + Send + Sync>>,
}

#[allow(dead_code)] // the preview binaries use a subset
impl AppContext {
    pub fn new() -> Self {
        Self::default()
    }

    /// Provide the one instance of a service type.
    pub fn provide<T: std::any::Any + Send + Sync>(&mut self, service: std::sync::Arc<T>) -> &mut Self {
        self.typed.insert(std::any::TypeId::of::<T>(), service);
        self
    }

    /// Provide a value by name (for shared values whose type isn't unique).
    pub fn provide_named<T: std::any::Any + Send + Sync>(&mut self, name: &str, value: std::sync::Arc<T>) -> &mut Self {
        self.named.insert(name.to_string(), value);
        self
    }

    pub fn try_get<T: std::any::Any + Send + Sync>(&self) -> Option<std::sync::Arc<T>> {
        self.typed.get(&std::any::TypeId::of::<T>()).and_then(|s| std::sync::Arc::clone(s).downcast::<T>().ok())
    }

    /// A service the OS provides. Missing services are a wiring bug in the
    /// host, never in an app, so this names exactly what's missing.
    pub fn get<T: std::any::Any + Send + Sync>(&self) -> std::sync::Arc<T> {
        self.try_get().unwrap_or_else(|| panic!("AppContext: no {} provided", std::any::type_name::<T>()))
    }

    pub fn try_named<T: std::any::Any + Send + Sync>(&self, name: &str) -> Option<std::sync::Arc<T>> {
        self.named.get(name).and_then(|s| std::sync::Arc::clone(s).downcast::<T>().ok())
    }

    pub fn named<T: std::any::Any + Send + Sync>(&self, name: &str) -> std::sync::Arc<T> {
        self.try_named(name).unwrap_or_else(|| panic!("AppContext: no {} named {name:?} provided", std::any::type_name::<T>()))
    }
}

/// How the registry builds an app: the shared services, and the manifest
/// id (one module can implement several apps, e.g. the Collection).
pub type AppFactory = fn(&AppContext, &str) -> Box<dyn App>;

thread_local! {
    static MENU_SCROLL: std::cell::Cell<(usize, usize, usize)> = const { std::cell::Cell::new((0, 0, 0)) };
    static STOP_REQUEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A STOP row in an app's own menu calls this from its `tick`. The runtime wrapper (`app_runtime::LazyApp`) that
/// ticked the app takes the request right after the tick and runs the same path as holding MIXER
/// (`App::stop_sound`), so an app needs no handle on the runtime. Thread-local: only the UI thread ticks apps.
pub fn request_stop() {
    STOP_REQUEST.with(|s| s.set(true));
}

/// Takes (and clears) a pending `request_stop`. Runtime wrapper only.
pub fn take_stop_request() -> bool {
    STOP_REQUEST.with(|s| s.replace(false))
}

/// Where the menu window last drawn sits in its list: (first row shown, rows in
/// all, rows shown). The scroll rail reads it; it is written by `slint_windowed_rows`.
#[allow(dead_code)] // read by the Slint front end
pub fn menu_scroll() -> (usize, usize, usize) {
    MENU_SCROLL.with(|m| m.get())
}
