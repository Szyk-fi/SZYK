//! ASSIGN for every app that is not built on the play kit: its menu rows are the targets.
//!
//! The shared path. An app that lists its parameters through the common `App` trait (`slint_rows`,
//! `slint_row_shapes`, with `adjust_setting` or the menu's own knob-2 edit) can be routed without a line of
//! its own code: `MenuHost` presents the rows that are settings (a slider, a toggle, a pick) as the
//! controls of a `PlayHost`, and `assign::Engine` pushes them like it pushes a kit app's dials.
//!
//! A row is moved the way the player moves it, by stepping (the same way `defaults.rs` puts a row back to
//! its starting value, which every app is tested against): nothing is assigned behind the app's back, so its
//! own clamping, side effects and audio stay real. The offset is closed-loop: the host steps the row until
//! its shown position is within half a step of where the engine wants it, and letting go steps it back to
//! the exact value it had.
//!
//! Only continuous rows are pushed (`RowShape::Slider`); toggles and picks are shown, never pushed.

use crate::app::assign::{AssignView, Engine, Frame, Table};
use crate::app::play_kit::PlayHost;
use crate::app::{App, Input, RowShape};
use std::collections::HashMap;

/// Most steps one row takes in one frame.
const MAX_STEPS: usize = 128;

/// One menu row that is a setting.
#[derive(Clone, Debug)]
pub struct Row {
    /// Index into `slint_rows`.
    pub row: usize,
    /// Unique among the rows (a repeated label is told apart by its group header).
    pub label: String,
    /// As the app lists it.
    pub raw: String,
    pub value: String,
    pub norm: Option<f32>,
    pub stepped: bool,
    pub steps: usize,
}

fn is_setting(shape: RowShape) -> bool {
    matches!(shape, RowShape::Slider(_) | RowShape::Toggle(_) | RowShape::Choice(..))
}

/// The settings among an app's menu rows.
pub fn rows_of(app: &dyn App) -> Vec<Row> {
    let rows = app.slint_rows();
    let shapes = app.slint_row_shapes();
    let shapes_ok = shapes.len() == rows.len();
    let mut out: Vec<(Row, String)> = Vec::new();
    let mut group = String::new();
    for (i, (label, value, is_group)) in rows.iter().enumerate() {
        if *is_group {
            group = label.trim().to_string();
            continue;
        }
        let shape = if shapes_ok { shapes[i] } else { RowShape::from_text(value, false) };
        if !is_setting(shape) {
            continue;
        }
        let (norm, stepped, steps) = match shape {
            RowShape::Slider(f) => (Some(f.clamp(0.0, 1.0)), false, 0),
            RowShape::Toggle(on) => (Some(if on { 1.0 } else { 0.0 }), true, 2),
            RowShape::Choice(i, n) => (Some(i as f32 / (n.max(2) - 1) as f32), true, n),
            _ => (None, true, 0),
        };
        let raw = label.trim().to_string();
        out.push((Row { row: i, label: raw.clone(), raw, value: value.clone(), norm, stepped, steps }, group.clone()));
    }
    // Labels the engine can find a row by: a repeated one takes its group's name, then a number.
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (r, _) in &out {
        *seen.entry(r.raw.clone()).or_default() += 1;
    }
    for (r, g) in out.iter_mut() {
        if seen[&r.raw] > 1 && !g.is_empty() {
            r.label = format!("{} \u{B7} {}", r.raw, g);
        }
    }
    let mut count: HashMap<String, usize> = HashMap::new();
    for (r, _) in &out {
        *count.entry(r.label.clone()).or_default() += 1;
    }
    let mut at: HashMap<String, usize> = HashMap::new();
    for (r, _) in out.iter_mut() {
        if count[&r.label] > 1 {
            let k = at.entry(r.label.clone()).or_default();
            *k += 1;
            r.label = format!("{} #{}", r.label, k);
        }
    }
    out.into_iter().map(|(r, _)| r).collect()
}

/// What the host has learned about moving a row.
#[derive(Clone, Copy, Debug)]
struct RowMem {
    /// Norm change per click, as last seen.
    step: f32,
    /// `adjust_setting` moves it (Some(true)), only the menu's knob does (Some(false)), not tried yet (None).
    adjust: Option<bool>,
    /// A click up lowers the position (a reversed row).
    invert: bool,
    /// Clicks the engine has moved the row by since it was at rest (so a restore can undo them one for one).
    net: i32,
    /// Where the row stood at rest (its norm before the first click of `net`).
    home: f32,
}

impl Default for RowMem {
    fn default() -> Self {
        RowMem { step: 0.01, adjust: None, invert: false, net: 0, home: 0.0 }
    }
}

/// A read-only picture of an app's rows, for the sheet.
pub struct Snapshot {
    rows: Vec<Row>,
}

impl Snapshot {
    pub fn of(app: &dyn App) -> Snapshot {
        Snapshot { rows: rows_of(app) }
    }
}

macro_rules! read_methods {
    () => {
        fn kit_control_count(&self) -> usize {
            self.rows.len()
        }
        fn kit_label(&self, i: usize) -> String {
            self.rows.get(i).map_or_else(String::new, |r| r.label.clone())
        }
        fn kit_value(&self, i: usize) -> String {
            self.rows.get(i).map_or_else(String::new, |r| r.value.clone())
        }
        fn kit_norm(&self, i: usize) -> Option<f32> {
            self.rows.get(i).and_then(|r| r.norm)
        }
        fn kit_stepped(&self, i: usize) -> bool {
            self.rows.get(i).is_none_or(|r| r.stepped)
        }
        fn kit_steps(&self, i: usize) -> usize {
            self.rows.get(i).map_or(0, |r| r.steps)
        }
    };
}

impl PlayHost for Snapshot {
    read_methods!();
    fn kit_edit(&mut self, _i: usize, _delta: i32) {}
    fn kit_reset(&mut self, _i: usize) {}
    fn kit_set_norm(&mut self, _i: usize, _v: f32) {}
}

/// An app's menu rows as the controls the engine pushes.
pub struct MenuHost<'a> {
    app: &'a mut dyn App,
    rows: Vec<Row>,
    mem: &'a mut HashMap<String, RowMem>,
}

impl<'a> MenuHost<'a> {
    fn new(app: &'a mut dyn App, mem: &'a mut HashMap<String, RowMem>) -> Self {
        let rows = rows_of(app);
        MenuHost { app, rows, mem }
    }

    fn refresh(&mut self) {
        self.rows = rows_of(self.app);
    }

    /// The row `i` is now (the list can change under an edit); None if it is gone.
    fn find(&self, label: &str, hint: usize) -> Option<usize> {
        if self.rows.get(hint).is_some_and(|r| r.label == label) { Some(hint) } else { self.rows.iter().position(|r| r.label == label) }
    }

    fn mem_of(&mut self, label: &str) -> &mut RowMem {
        self.mem.entry(label.to_string()).or_default()
    }

    /// The index of row `i` among `instrument_settings`, if the app lists it there.
    fn setting_index(&self, i: usize) -> Option<usize> {
        let raw = &self.rows[i].raw;
        let ordinal = self.rows[..i].iter().filter(|r| &r.raw == raw).count();
        let settings = self.app.instrument_settings();
        settings.iter().enumerate().filter(|(_, s)| s.label.trim() == raw).nth(ordinal).map(|(k, _)| k)
    }

    /// One click on row `i` (+1 / -1), counted in the row's ledger. True if its shown value changed.
    fn step(&mut self, i: usize, dir: i32) -> bool {
        let label = self.rows.get(i).map(|r| r.label.clone());
        let moved = self.step_raw(i, dir);
        if let (true, Some(label)) = (moved, label) {
            self.mem_of(&label).net += dir.signum();
        }
        moved
    }

    fn step_raw(&mut self, i: usize, dir: i32) -> bool {
        let Some(row) = self.rows.get(i).cloned() else { return false };
        let dir = if self.mem_of(&row.label).invert { -dir } else { dir };
        let adjust = self.mem_of(&row.label).adjust;
        if adjust != Some(false) {
            if let Some(idx) = self.setting_index(i) {
                self.app.adjust_setting(idx, dir);
                self.refresh();
                if let Some(now) = self.find(&row.label, i) {
                    if self.rows[now].value != row.value || self.rows[now].norm != row.norm {
                        self.mem_of(&row.label).adjust = Some(true);
                        return true;
                    }
                }
                if adjust == Some(true) {
                    return false; // it moves this way: this click hit the end
                }
            }
            self.mem_of(&row.label).adjust = Some(false);
        }
        // The menu's own edit: select the row, click knob 2, put the cursor back.
        let sel = self.app.slint_selected();
        self.app.tick(&Input { navigation_steps: row.row as i32 - sel as i32, knob2: dir, ..Input::default() });
        let now = self.app.slint_selected();
        if now != sel {
            self.app.tick(&Input { navigation_steps: sel as i32 - now as i32, ..Input::default() });
        }
        self.refresh();
        self.find(&row.label, i).is_some_and(|k| self.rows[k].value != row.value || self.rows[k].norm != row.norm)
    }
}

impl PlayHost for MenuHost<'_> {
    read_methods!();

    fn kit_edit(&mut self, i: usize, delta: i32) {
        for _ in 0..delta.unsigned_abs().min(8) {
            if !self.step(i, delta.signum()) {
                break;
            }
        }
    }

    fn kit_reset(&mut self, i: usize) {
        if let Some(r) = self.rows.get(i).map(|r| r.row) {
            self.app.reset_row(r);
            self.refresh();
        }
    }

    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let mut target = v.clamp(0.0, 1.0);
        let Some(label) = self.rows.get(i).map(|r| r.label.clone()) else { return };
        let mut at = i;
        let Some(start) = self.rows.get(at).and_then(|r| r.norm) else { return };
        if self.mem_of(&label).net != 0 && (start - self.mem_of(&label).home).abs() < 1e-6 {
            self.mem_of(&label).net = 0; // back at rest by another way
        }
        let mem = *self.mem_of(&label);
        if mem.net == 0 {
            self.mem_of(&label).home = start;
        } else if (target - mem.home).abs() <= (mem.step * 0.5).max(0.0015) {
            // Going home: undo the clicks one for one, so a row off its own click grid still lands exactly.
            for _ in 0..(MAX_STEPS * 2) {
                let net = self.mem_of(&label).net;
                if net == 0 {
                    break;
                }
                if !self.step(at, -net.signum()) {
                    break;
                }
                let Some(now) = self.find(&label, at) else { return };
                at = now;
            }
            // A row whose clicks are not equal (it speeds up when turned fast) can still be short: finish closed-loop
            // to the exact resting value.
            target = mem.home;
            self.mem_of(&label).net = 0;
        }
        for _ in 0..MAX_STEPS {
            let Some(cur) = self.rows.get(at).and_then(|r| r.norm) else { return };
            let mem = *self.mem_of(&label);
            // Within half a click of the target: as close as this row can get.
            if (target - cur).abs() <= (mem.step * 0.5).max(0.0015) {
                return;
            }
            let dir = if target > cur { 1 } else { -1 };
            if !self.step(at, dir) {
                return;
            }
            let Some(now) = self.find(&label, at) else { return };
            at = now;
            let after = self.rows[at].norm.unwrap_or(cur);
            if after != cur {
                let m = self.mem_of(&label);
                m.step = (after - cur).abs().max(1e-4);
            }
            if (after - target).abs() >= (cur - target).abs() {
                // It moved away from the target (a reversed row) or overshot: undo and learn.
                self.step(at, -dir);
                let moved_wrong_way = (after > cur) != (dir > 0);
                if moved_wrong_way {
                    let m = self.mem_of(&label);
                    m.invert = !m.invert;
                }
                return;
            }
        }
    }
}

#[cfg(test)]
/// Apps that cannot take part, with the reason. The registry test keeps this list honest in both directions:
/// an app on it must really have nothing to route, and an app off it must route.
pub const EXCLUDED: &[(&str, &str)] = &[
    ("liquid_light", "dedicated visual performance surface with its own gesture and modulation controls"),
    ("prism_3d", "native GPU panel owns the visual controls; no generic adjustable rows"),
    ("super_synth", "dedicated four-layer performance surface owns its note and parameter controls"),
    // Utilities: lists, browsers, status pages and wiring screens with nothing continuous to push.
    ("cards", "utility: card browser, no continuous parameter"),
    ("probe", "utility: I/O card tool list and SD file browser, no continuous parameter"),
    ("controller", "utility: the Controls page itself (device diagram and bindings)"),
    ("cv_out", "utility: CV output setup, no continuous parameter on the menu"),
    ("files", "utility: file browser"),
    ("midi_learn", "utility: MIDI mapping list"),
    ("norns", "utility: script host, rows are script choices"),
    ("now_playing", "utility: status page"),
    ("pads", "utility: pad setup page, choices only"),
    ("projects", "utility: project browser"),
    ("samples", "utility: sample browser"),
    // Instruments that already read the stick, the hands and the shoulders themselves: a second route would fight
    // their own gestures, so they keep them (their gestures are in the app's own help).
    ("podcast", "reads the dial, pads and shoulders itself (level nudges, pad keys, record and marker keys are the app's own)"),
    ("acidlab", "reads the stick, hands and shoulders itself (skin and sequencer gestures)"),
    ("colossus", "reads the stick, hands, pad pressure and shoulders itself (bend, brilliance, vibrato and key pressure are the instrument's own gestures)"),
    ("pomplemouse", "reads the stick (bend and wheel), the shoulders (sustain, next page) and the pads itself; its own panel, arpeggiator, pattern and scenes already move every control"),
    ("amp_neural", "reads the stick, hands and shoulders itself (amp macro gestures)"),
    ("analog_drums", "reads the stick, hands and shoulders itself (drum pad gestures)"),
    ("busker", "reads the stick, hands and shoulders itself (footswitch, part, loop and scene pad gestures)"),
    ("cairn", "reads the stick, hands and shoulders itself (track, key and pad gestures of the beginner studio)"),
    ("runnel", "reads the D-pad, SELECT, the shoulders (SHIFT) and every pad itself; the cursor, the pad legend and the soft keys already reach every control"),
    ("weave", "reads the D-pad, SELECT, the shoulders, the pads and the depth sensors itself (the wires take the hands, the wheel, two jacks and an LFO)"),
    ("arc", "reads the stick, hands and shoulders itself (ring gestures)"),
    ("arc_knobs", "reads the stick, hands and shoulders itself (its own gestures)"),
    ("arp", "reads the stick, hands and shoulders itself (arpeggiator gestures)"),
    ("bebot", "reads the stick, hands and shoulders itself (touch voice)"),
    ("dread", "reads the stick, hands and shoulders itself (expression sources of its own mod matrix)"),
    ("membrane", "reads the stick, pad pressure and shoulders itself (the stick pushes stiffness and damping, L1 freezes the surface)"),
    ("constellation", "reads the stick, pads, depth sensors and shoulders itself (pads play the chord and the stars, the stick pushes mood and pulse, L1 + left / right is mood, the hands add stars and mood)"),
    ("skyveil", "reads the stick, pads, depth sensors and shoulders itself (pads set the root, the stick pushes activity and colour, L1 + left / right is activity, a stick click is a breakup)"),
    ("tidepool", "reads the stick, pads, shoulders and D-pad itself (pads wake creatures, the stick is the current, R1 calls a predator, a stick click calms the pool)"),
    ("orrery", "reads the stick, pads, shoulders and D-pad itself (pads toggle the steps of the focused ring, the stick picks the ring and its sound, R1 adds a ring, L1 + SELECT keeps a moment)"),
    ("chisel", "reads the stick, depth sensors and shoulders itself (a hand over the sensors sculpts the sound, the stick turns the 3D view, left / right picks the view, select freezes, a stick click records a take, R1 opens the settings)"),
    ("chipset", "reads the stick, pads, pad pressure and shoulders itself (pads play the scale or the drum kit, the stick bends and adds vibrato, pressure shapes the note, left / right picks the view, up / down the voice, L1 + left / right the chord, R1 opens the settings)"),
    ("encore", "reads the pads, stick, depth sensors, shoulders and D-pad itself (top pads hold or mute the four lanes, middle pads play the held lane, bottom pads keep 1, 2, 4 or 8 bars, the hands move two controls of the held lane, a stick click undoes the last keep, R1 opens the settings)"),
    ("scribble", "reads the platter, pads, depth sensors, shoulders and D-pad itself (the platter plays the mode on screen, the two top rows of pads are its eight tiles, the third row its four words, the bottom row its choice, up / down changes the mode, left / right steps the sound, select starts the motor, R1 opens the settings)"),
    ("etch", "reads the platter, pads, depth sensors, shoulders and D-pad itself (the platter is the hand in REC and the motor's in PLAY, the 16 pads recall and save the 16 patterns, L1 holds the fader, up / down changes the mode, left / right steps the library, the first dial is the tempo, select starts play, R1 opens the settings)"),
    ("fathom", "reads the platter, pads, depth sensors, shoulders and D-pad itself (the platter is the tape: its mode is on screen, the pads play the voices, the score and the scenes, the hands move the space, up / down chooses, the first dial edits it, the second is the weather, L1 + up / down changes the screen, select plays, R1 opens the settings)"),
    ("foundry", "reads the pads (strikes, pressure rolls, mute, solo, scenes) and the slide takes the dials, shoulders, D-pad and platter itself"),
    ("phrase", "reads the pads, stick click, shoulders and D-pad itself (pads 1 to 4 pick and lock the lane, pad 5 plays, 6 generates, 7 and 8 undo and redo, 9 compares A and B, L1 generates, the left and right keys change the view, a stick click plays, R1 opens the settings)"),
    ("vantage", "reads the stick, pads, depth sensors and shoulders itself (the hands play, pads play the scale, the stick bends and adds vibrato, L1 + left / right is the mode, a stick click latches, R1 opens the settings)"),
    ("murmur", "reads the stick, pad pressure and shoulders itself (the stick pushes stretch and cloud, L1 narrows the cloud)"),
    ("bent", "reads the stick, pads and shoulders itself (the stick pushes cutoff and resonance, L1 latches bends)"),
    ("graft", "reads the stick, pad pressure and shoulders itself (the stick pushes morph and vibrato, L1 holds the level)"),
    ("leviathan", "reads the stick, pad pressure, shoulders and the platter itself (the stick pushes Dread and Size, pressure opens the filter, L1 drops the pitch, a stick click starts a riser, the platter is the tape)"),
    ("plate", "reads the stick, pad pressure and shoulders itself (the stick moves the pickup, L1 damps the plate)"),
    ("throat", "reads the stick, pad pressure and shoulders itself (the stick pushes tension and breath, L1 holds the shape)"),
    ("flock", "reads the stick, pad pressure and shoulders itself (the stick pushes cohesion and lift, L1 freezes the flight)"),
    ("kepler", "reads the stick, pad pressure and shoulders itself (the stick pushes gravity and doppler, L1 launches a planet)"),
    ("strange", "reads the stick, pad pressure and shoulders itself (the stick pushes chaos and warp, L1 holds the note)"),
    ("monsoon", "reads the stick, pad pressure and shoulders itself (the stick pushes weather and wind, L1 holds the weather)"),
    ("tectonic", "reads the stick, pads, pad pressure and the platter itself (the stick pushes cutoff and drive, pressure opens the filter, a stick click is a quake, the platter on HOME scrubs the evolution clock)"),
    ("biome", "reads the stick, pad pressure and shoulders itself (the stick pushes climate and mutation, L1 holds the world)"),
    ("tank", "reads the stick, pad pressure and shoulders itself (the stick moves the microphones, L1 + pad builds a wall)"),
    ("gearbox", "reads the stick, pads and shoulders itself (the stick pushes motor and slip, L1 + brake cuts a new gear)"),
    ("ostinato", "reads the stick and shoulders itself (the stick pushes build and drift, a click restarts the cells)"),
    ("monolith", "reads the stick and shoulders itself (the stick pushes tension and riser, a click fires the blast now)"),
    ("terrain", "reads the stick, pad pressure and shoulders itself (the stick flies the loop, L1 + pad raises a hill)"),
    ("conductor", "reads the depth sensors, the stick and the pads itself (the left hand is the dynamics, the right hand beats the tempo)"),
    ("duet", "reads the stick, pad pressure and shoulders itself (the pads are its keyboard, L1 + click steps the audio source)"),
    ("gesture", "reads the stick, the depth sensors and pad pressure itself (they are what it records)"),
    ("contour", "reads the pads itself (any pad fires the shape); R1 is its menu"),
    ("sweep", "reads the pads and depth sensors itself (hold a pad for a move); R1 is its menu"),
    ("patina", "reads the pads and depth sensors itself (a pad picks the wear, a hand ages it); R1 is its menu"),
    ("compare", "a panel of its own with R1 as its menu; it plays nothing from the stick or pads"),
    ("emcee", "reads the stick, hands and shoulders itself (MC gestures)"),
    ("grid", "reads the stick, hands and shoulders itself (grid performance)"),
    ("keyboard", "reads the stick, hands and shoulders itself (pitch and mod)"),
    ("loom", "reads the stick, hands and shoulders itself (weave gestures)"),
    ("looper", "reads the stick, hands and shoulders itself (loop gestures)"),
    ("oc", "reads the stick, hands and shoulders itself (Ornament and Crime)"),
    ("orca", "reads the stick, hands and shoulders itself (grid cursor)"),
    ("pedalboard", "reads the stick, hands and shoulders itself (pedal gestures)"),
    ("prophet", "reads the stick, hands and shoulders itself (wheel and gestures)"),
    ("slicer", "reads the stick, hands and shoulders itself (slice gestures)"),
    ("studio", "reads the stick, hands and shoulders itself (tempo and view gestures)"),
    ("theremin", "reads the stick, hands and shoulders itself (the hands are the instrument)"),
    ("tuner", "reads the stick, hands and shoulders itself (reference pitch)"),
    ("vocoder", "reads the stick, hands and shoulders itself (formant gestures)"),
];

/// Why an app that is not on the play kit cannot be routed through its menu, or None if it can.
pub fn menu_exclusion(app: &dyn App) -> Option<&'static str> {
    if app.play_surface() {
        return Some("plays the stick, hands and shoulders itself");
    }
    if !rows_of(app).iter().any(|r| !r.stepped) {
        return Some("has no continuous parameter to push");
    }
    None
}

/// The generic router of one app: its table, what it learned about moving rows, and the sheet's state.
pub struct GenericAssign {
    pub engine: Engine,
    mem: HashMap<String, RowMem>,
    open: bool,
    last_sel: Option<usize>,
    frame: u64,
    available: bool,
}

impl GenericAssign {
    pub fn new(app_id: &str, persist: bool) -> GenericAssign {
        let key = crate::util::instance::save_key(app_id);
        let path = persist.then(|| crate::app::play_kit::saves_root().join(&key).join("routes.json"));
        GenericAssign { engine: Engine::new(Table::default(), path), mem: HashMap::new(), open: false, last_sel: None, frame: 0, available: false }
    }

    /// The sheet can be opened for this app (it has something to push).
    pub fn available(&self) -> bool {
        self.available
    }

    /// The app should be handed the stick, the hands and the pads (not navigation): something is assigned to them,
    /// or the sheet is open and the player is trying the sources.
    pub fn takes_surface(&self) -> bool {
        self.available && (self.open || self.engine.table.wants_surface() || self.engine.learning())
    }

    /// After the app's own tick: apply the sheet's edits and push the table.
    pub fn tick(&mut self, app: &mut dyn App, input: &Input) {
        self.frame += 1;
        if self.frame % 30 == 1 {
            self.available = menu_exclusion(app).is_none();
        }
        self.open = input.assign_open;
        if !self.available {
            return;
        }
        let busy = self.open || input.assign.is_some() || self.engine.learning() || self.engine.table.wants_surface() || self.engine.busy();
        if !busy {
            return;
        }
        let mut host = MenuHost::new(app, &mut self.mem);
        // Learn also listens to the menu cursor: moving it onto a row is touching that row.
        let sel = host.app.slint_selected();
        let touched = if self.engine.learning() && self.last_sel.is_some_and(|l| l != sel) {
            host.rows.iter().position(|r| r.row == sel)
        } else {
            None
        };
        self.last_sel = Some(sel);
        if let Some(cmd) = input.assign {
            self.engine.command(&mut host, cmd);
        }
        let firmest = input.pad_pressure.iter().zip(input.grid.iter()).filter(|(_, &g)| g).map(|(&p, _)| p).fold(0.0f32, f32::max);
        let frame = Frame {
            stick: input.stick,
            click: input.stick_click,
            hands: input.hands,
            mod_wheel: input.mod_wheel,
            aftertouch: input.aftertouch,
            pressure: firmest,
            setting: false,
            touched,
        };
        self.engine.run(&mut host, &frame, &[]);
    }

    pub fn view(&self, app: &dyn App, name: &str) -> AssignView {
        self.engine.view(&Snapshot::of(app), name)
    }

    /// Lets go of every push (the app is left).
    pub fn release(&mut self, app: &mut dyn App) {
        let mut host = MenuHost::new(app, &mut self.mem);
        self.engine.release(&mut host);
        self.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::assign::{Cmd, Source};
    use crate::display::FrameBuffer;

    /// A menu app with a continuous row in 1 % clicks, a coarse one in 10 % clicks, a toggle, a pick and a readout.
    struct Menu {
        a: i32,
        b: i32,
        on: bool,
        pick: usize,
        sel: usize,
        adjust_works: bool,
    }
    impl Menu {
        fn new(adjust_works: bool) -> Menu {
            Menu { a: 50, b: 5, on: false, pick: 0, sel: 0, adjust_works }
        }
        fn rows(&self) -> Vec<(String, String, bool)> {
            vec![
                ("MAIN".into(), String::new(), true),
                ("Level".into(), format!("{}%", self.a), false),
                ("Coarse".into(), format!("{}", self.b), false),
                ("Gate".into(), if self.on { "On".into() } else { "Off".into() }, false),
                ("Shape".into(), ["Sine", "Saw", "Square"][self.pick].into(), false),
                ("Clock".into(), "120 bpm".into(), false),
            ]
        }
    }
    impl App for Menu {
        fn tick(&mut self, input: &Input) {
            self.sel = (self.sel as i32 + input.navigation_steps).clamp(0, 4) as usize;
            // list rows: 0 Level, 1 Coarse, 2 Gate, 3 Shape, 4 Clock (the group is not selectable)
            let d = input.knob2;
            if d != 0 {
                match self.sel {
                    0 => self.a = (self.a + d).clamp(0, 100),
                    1 => self.b = (self.b + d).clamp(0, 10),
                    2 => self.on = d > 0,
                    3 => self.pick = (self.pick as i32 + d).rem_euclid(3) as usize,
                    _ => {}
                }
            }
        }
        fn draw(&mut self, _: &mut FrameBuffer) {}
        fn slint_rows(&self) -> Vec<(String, String, bool)> {
            self.rows()
        }
        fn slint_selected(&self) -> usize {
            // the cursor counts rows including the group header
            self.sel + 1
        }
        fn slint_row_shapes(&self) -> Vec<RowShape> {
            vec![RowShape::Group, RowShape::Slider(self.a as f32 / 100.0), RowShape::Slider(self.b as f32 / 10.0), RowShape::Toggle(self.on), RowShape::choice(self.pick, 3), RowShape::Plain]
        }
        fn instrument_settings(&self) -> Vec<crate::app::Setting> {
            self.rows().into_iter().filter(|r| !r.2).map(|(label, value, _)| crate::app::Setting { label, value }).collect()
        }
        fn adjust_setting(&mut self, index: usize, delta: i32) {
            if !self.adjust_works {
                return;
            }
            match index {
                0 => self.a = (self.a + delta).clamp(0, 100),
                1 => self.b = (self.b + delta).clamp(0, 10),
                _ => {}
            }
        }
    }

    /// What `LazyApp::tick` does: the app's own tick, then the generic router.
    fn drive(g: &mut GenericAssign, m: &mut Menu, input: Input) {
        m.tick(&input);
        g.tick(m, &input);
    }
    fn with(cmd: Cmd) -> Input {
        Input { assign: Some(cmd), assign_open: true, ..Default::default() }
    }

    #[test]
    fn only_settings_are_targets_and_only_continuous_ones_are_pushable() {
        let m = Menu::new(true);
        let rows = rows_of(&m);
        assert_eq!(rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), vec!["Level", "Coarse", "Gate", "Shape"], "the group header and the readout are not controls");
        assert!(!rows[0].stepped && !rows[1].stepped && rows[2].stepped && rows[3].stepped);
        assert_eq!(menu_exclusion(&m), None);
    }

    #[test]
    fn repeated_labels_are_told_apart_by_their_group() {
        struct Two;
        impl App for Two {
            fn tick(&mut self, _: &Input) {}
            fn draw(&mut self, _: &mut FrameBuffer) {}
            fn slint_rows(&self) -> Vec<(String, String, bool)> {
                vec![("TRACK 1".into(), "".into(), true), ("Level".into(), "50%".into(), false), ("TRACK 2".into(), "".into(), true), ("Level".into(), "60%".into(), false)]
            }
        }
        let labels: Vec<String> = rows_of(&Two).into_iter().map(|r| r.label).collect();
        assert_eq!(labels, vec!["Level \u{B7} TRACK 1", "Level \u{B7} TRACK 2"]);
    }

    #[test]
    fn a_stick_assigned_to_a_menu_row_pushes_it_and_letting_go_restores_it_exactly() {
        for adjust in [true, false] {
            let mut m = Menu::new(adjust);
            let mut g = GenericAssign::new("t", false);
            drive(&mut g, &mut m, with(Cmd::Target { src: 0, slot: 0, control: 0 }));
            assert!(g.takes_surface(), "an assigned stick is the app's to use, not the menu's");
            drive(&mut g, &mut m, with(Cmd::Amount { src: 0, slot: 0, pct: 40 }));
            for _ in 0..4 {
                drive(&mut g, &mut m, Input { stick: [1.0, 0.0], assign_open: true, ..Default::default() });
            }
            assert!((m.a - 90).abs() <= 1, "adjust={adjust}: 50% + 40% = {}", m.a);
            assert_eq!(m.sel, 0, "the menu cursor was not dragged along");
            for _ in 0..4 {
                drive(&mut g, &mut m, Input { stick: [-1.0, 0.0], assign_open: true, ..Default::default() });
            }
            assert!((m.a - 10).abs() <= 1, "inverted by the stick going left: {}", m.a);
            for _ in 0..4 {
                drive(&mut g, &mut m, Input { assign_open: true, ..Default::default() });
            }
            assert_eq!(m.a, 50, "adjust={adjust}: back to exactly the value it had");
            assert_eq!((m.b, m.on, m.pick), (5, false, 0), "nothing else moved");
        }
    }

    #[test]
    fn a_coarse_row_moves_in_its_own_clicks_and_still_comes_back() {
        let mut m = Menu::new(true);
        let mut g = GenericAssign::new("t", false);
        drive(&mut g, &mut m, with(Cmd::Target { src: 3, slot: 0, control: 1 }));
        drive(&mut g, &mut m, with(Cmd::Amount { src: 3, slot: 0, pct: 100 }));
        for _ in 0..4 {
            drive(&mut g, &mut m, Input { hands: [0.5, 0.0], assign_open: true, ..Default::default() });
        }
        assert!((m.b - 10).abs() <= 1, "50% of the range up from 5: {}", m.b);
        for _ in 0..4 {
            drive(&mut g, &mut m, Input { assign_open: true, ..Default::default() });
        }
        assert_eq!(m.b, 5);
    }

    #[test]
    fn a_toggle_or_a_pick_is_refused_as_a_target() {
        let mut m = Menu::new(true);
        let mut g = GenericAssign::new("t", false);
        drive(&mut g, &mut m, with(Cmd::Target { src: 0, slot: 0, control: 2 }));
        drive(&mut g, &mut m, with(Cmd::Target { src: 0, slot: 0, control: 3 }));
        assert!(g.engine.table.slots[0].is_empty());
        drive(&mut g, &mut m, Input { stick: [1.0, 1.0], assign_open: true, ..Default::default() });
        assert_eq!((m.on, m.pick), (false, 0));
    }

    #[test]
    fn learn_takes_the_row_the_menu_cursor_lands_on() {
        let mut m = Menu::new(true);
        let mut g = GenericAssign::new("t", false);
        drive(&mut g, &mut m, with(Cmd::Learn { src: 6, slot: 0 }));
        assert!(g.engine.learning());
        // the player closes the sheet and moves the cursor to "Coarse"
        drive(&mut g, &mut m, Input::default());
        drive(&mut g, &mut m, Input { navigation_steps: 1, ..Default::default() });
        assert!(!g.engine.learning());
        assert_eq!(g.engine.table.slots[Source::Aftertouch.index()][0].label, "Coarse");
    }

    #[test]
    fn clearing_everything_restores_the_row_and_the_menu_navigates_again() {
        let mut m = Menu::new(true);
        let mut g = GenericAssign::new("t", false);
        drive(&mut g, &mut m, with(Cmd::Target { src: 0, slot: 0, control: 0 }));
        for _ in 0..3 {
            drive(&mut g, &mut m, Input { stick: [1.0, 0.0], assign_open: true, ..Default::default() });
        }
        assert!(m.a > 50);
        drive(&mut g, &mut m, with(Cmd::ClearAll));
        assert_eq!(m.a, 50);
        drive(&mut g, &mut m, Input::default());
        assert!(!g.takes_surface(), "nothing assigned: the stick navigates again");
    }

    #[test]
    fn a_list_with_nothing_continuous_has_no_sheet() {
        struct Switches;
        impl App for Switches {
            fn tick(&mut self, _: &Input) {}
            fn draw(&mut self, _: &mut FrameBuffer) {}
            fn slint_rows(&self) -> Vec<(String, String, bool)> {
                vec![("Gate".into(), "On".into(), false)]
            }
        }
        assert!(menu_exclusion(&Switches).is_some());
        let mut g = GenericAssign::new("t", false);
        g.tick(&mut Switches, &Input::default());
        assert!(!g.available());
    }

    /// Every installed app is routed or on the documented exclusion list, an app that routes through its menu never
    /// pushes a choice, and clearing puts the pushed row back to the value it showed.
    #[test]
    fn every_installed_app_is_routed_or_documented_as_excluded() {
        use crate::app::assign::Routing;
        use crate::modbus::ModBus;
        use crate::registry::{manifest_contract_tests::test_context, Registry};
        use std::sync::Arc;
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let _y = crate::apps::yarns::tests::fresh();
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let (mut kit, mut own, mut menu) = (Vec::new(), Vec::new(), Vec::new());
        let (mut excluded, mut bad) = (Vec::new(), Vec::new());
        let only = std::env::var("PORTAMAX_ASSIGN_ONLY").ok();
        for (m, (_name, app)) in manifests.iter().zip(apps.iter_mut()) {
            if only.as_deref().is_some_and(|o| o != m.id) {
                continue;
            }
            app.on_enter();
            app.tick(&Input::default());
            app.tick(&Input::default());
            if app.play_column().is_some() {
                app.tick(&Input::default());
            }
            match app.assign_routing() {
                Routing::Kit => kit.push(m.id.clone()),
                Routing::Own => own.push(m.id.clone()),
                Routing::Excluded(why) => {
                    if why.is_empty() {
                        bad.push(format!("{}: excluded without a reason", m.id));
                    }
                    if !EXCLUDED.iter().any(|(id, _)| *id == m.id) {
                        bad.push(format!("{}: excluded ({why}) but not on the documented list", m.id));
                    }
                    excluded.push(format!("{} ({why})", m.id));
                }
                Routing::Unknown => bad.push(format!("{}: routing unknown", m.id)),
                Routing::Menu => {
                    menu.push(m.id.clone());
                    if EXCLUDED.iter().any(|(id, _)| *id == m.id) {
                        bad.push(format!("{}: on the exclusion list but it routes", m.id));
                    }
                    let open = |cmd: Option<Cmd>, stick: [f32; 2]| Input { assign: cmd, assign_open: true, stick, ..Input::default() };
                    let Some(idx) = app.assign_view().map(|v| v.targets).unwrap_or_default().iter().position(|t| t.pushable) else {
                        bad.push(format!("{}: routes but nothing is pushable", m.id));
                        continue;
                    };
                    let before = app.assign_view().map(|v| v.targets).unwrap_or_default();
                    app.tick(&open(Some(Cmd::Target { src: 0, slot: 0, control: idx as u16 }), [0.0, 0.0]));
                    for _ in 0..4 {
                        app.tick(&open(None, [1.0, 0.0]));
                    }
                    for _ in 0..4 {
                        app.tick(&open(None, [-1.0, 0.0]));
                    }
                    let during = app.assign_view().map(|v| v.targets).unwrap_or_default();
                    for (k, t) in before.iter().enumerate() {
                        if !t.pushable && during.get(k).is_some_and(|d| d.value != t.value) {
                            bad.push(format!("{}: pushed a choice ({}: {} -> {})", m.id, t.label, t.value, during[k].value));
                        }
                    }
                    app.tick(&open(Some(Cmd::ClearAll), [0.0, 0.0]));
                    app.tick(&open(None, [0.0, 0.0]));
                    let after = app.assign_view().map(|v| v.targets).unwrap_or_default();
                    if let (Some(b), Some(a)) = (before.get(idx), after.get(idx)) {
                        if a.value != b.value {
                            eprintln!("DBG {} idx {} during {:?} after {:?}", m.id, idx, during.iter().map(|t| t.value.clone()).collect::<Vec<_>>(), after.iter().map(|t| t.value.clone()).collect::<Vec<_>>());
                            bad.push(format!("{}: {} did not come back ({} -> {})", m.id, b.label, b.value, a.value));
                        }
                    }
                }
            }
        }
        eprintln!("ASSIGN inventory: kit {} / own {} / menu {} / excluded {}", kit.len(), own.len(), menu.len(), excluded.len());
        eprintln!("ASSIGN kit: {}", kit.join(", "));
        eprintln!("ASSIGN own: {}", own.join(", "));
        eprintln!("ASSIGN menu: {}", menu.join(", "));
        eprintln!("ASSIGN excluded: {}", excluded.join("; "));
        for (id, why) in EXCLUDED {
            if only.is_none() && !excluded.iter().any(|e| e.starts_with(&format!("{id} "))) {
                bad.push(format!("{id}: on the list ({why}) but not excluded"));
            }
        }
        assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
    }
}
