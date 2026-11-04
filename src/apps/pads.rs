//! Pads: everything the player's hands produce, as a source node on the
//! patch map. Nothing is duplicated here: the shell publishes the frame's
//! controls to the `PlayerBus` (player_bus.rs), and this app is only the
//! manifest-declared node that turns them into cables.
//!
//! Outputs (all on the ModBus, written by the audio-thread processor):
//!
//! * `Pads: V/Oct`  the pitch of the sounding note, 1 V/oct like every
//!   `ModuleJacks` V/Oct input: 0.0 is middle C (MIDI 60), +0.2 is one
//!   octave up (the bus carries -1..1 for +-5 V, so 1.0 = 60 semitones).
//!   Mono, last-note priority: the newest held note wins and releasing it
//!   falls back to the newest still held. When everything is let go the
//!   pitch stays on the last note, as a keyboard's CV does.
//! * `Pads: Gate`   1 while any note is held (one gate, however many keys).
//! * `Pads: Trig`   a 15 ms pulse (at least two audio blocks, so a CV Tools
//!   lane cannot step over it) on the Gate's rising edge. Rolling from one
//!   held key to another keeps the gate up and does not fire again.
//! * `Pads: Pad 1` .. `Pad 16`  one gate per pad, in the grid's order.
//! * `Pads: Joystick X`, `Joystick Y` (-1..1) and `Hand L`, `Hand R` (0..1).
//!
//! The notes behind V/Oct and Gate are the pads (laid out as a scale, see
//! the Scale, Root and Octave rows; "Pad notes" off leaves the pads to
//! their own gates), MIDI in, the computer keyboard, and whatever the
//! Keyboard app plays (read through `NoteBus::tap`). If the Keyboard app is
//! armed while the pads also make notes, both are held notes here.
//!
//! The Notes output is the usual poly cable with velocity. Out of the box it
//! is not cabled to anything: it follows the screen, i.e. the pads play the
//! focused (or F2-armed) instrument exactly as before. Cabling it to an
//! instrument on the patch map pins the pads to that instrument, cutting it
//! leaves the pads to the cables alone (see `Routing::set_cable`).

use crate::app::{App, Input};
use crate::apps::kids_kit::{self as kit, Size2};
use crate::audio::AudioProcessor;
use crate::display::FrameBuffer;
use crate::modbus::ModBus;
use crate::app::music_scales::{degree, SCALE_TYPES};
use crate::note_bus::{FanOut, NoteBus, NoteInbox, NoteRoute, NoteView, INTERNAL};
use crate::player_bus::PlayerBus;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::Arc;

pub const NAME: &str = "Pads";
pub const ID: &str = "pads";
/// The Trig pulse, in seconds (and never shorter than two blocks).
pub const TRIG_SECONDS: f32 = 0.015;
const BASE_NOTE: i32 = 48;

/// The outputs in the order the manifest lists them.
pub fn outputs() -> Vec<String> {
    let mut v: Vec<String> = ["V/Oct", "Gate", "Trig"].iter().map(|s| format!("{NAME}: {s}")).collect();
    v.extend((1..=16).map(|i| format!("{NAME}: Pad {i}")));
    v.extend(["Joystick X", "Joystick Y", "Hand L", "Hand R"].iter().map(|s| format!("{NAME}: {s}")));
    v
}

struct Params {
    pad_notes: AtomicBool,
    scale: AtomicUsize,
    root: AtomicI32,
    octave: AtomicI32,
}

impl Params {
    fn new() -> Self {
        // Major, C, the octave of middle C's neighbour below: sixteen degrees up from C3.
        Params { pad_notes: AtomicBool::new(true), scale: AtomicUsize::new(1), root: AtomicI32::new(0), octave: AtomicI32::new(0) }
    }
    /// Pad `i` (grid order, row 0 on top) as a MIDI note: the bottom-left pad
    /// is the root, degrees rise to the right and then up the rows.
    fn pad_note(&self, i: usize) -> usize {
        let pos = (3 - i / 4) * 4 + i % 4;
        let n = BASE_NOTE + 12 * self.octave.load(Ordering::Relaxed) + self.root.load(Ordering::Relaxed) + degree(self.scale.load(Ordering::Relaxed), pos);
        n.clamp(0, 127) as usize
    }
}

/// A mono voice over the set of held notes: last-note priority.
pub struct MonoVoice {
    stamp: [u32; 128],
    prev: [bool; 128],
    clock: u32,
    last: u8,
}

impl MonoVoice {
    pub fn new() -> Self {
        MonoVoice { stamp: [0; 128], prev: [false; 128], clock: 0, last: 60 }
    }
    /// Takes the notes held this block; returns the gate (anything held).
    pub fn step(&mut self, held: &[bool; 128]) -> bool {
        let mut any = false;
        let mut newest: Option<usize> = None;
        for n in 0..128 {
            if held[n] {
                any = true;
                if !self.prev[n] {
                    self.clock += 1;
                    self.stamp[n] = self.clock;
                }
                if newest.is_none_or(|m| self.stamp[n] > self.stamp[m]) {
                    newest = Some(n);
                }
            }
            self.prev[n] = held[n];
        }
        if let Some(n) = newest {
            self.last = n as u8;
        }
        any
    }
    /// The note V/Oct sits on (the last one played).
    pub fn note(&self) -> u8 {
        self.last
    }
}

/// The V/Oct value for a MIDI note: 0 at middle C, 1.0 = 60 semitones.
pub fn voct_of(note: u8) -> f32 {
    (note as f32 - 60.0) / crate::modbus::VOCT_SEMITONES_PER_UNIT
}

#[derive(Clone, Copy, PartialEq)]
enum Row {
    Plays,
    InstSetting(usize),
    PadNotes,
    Scale,
    Root,
    Octave,
}
const ROWS: [Row; 5] = [Row::Plays, Row::PadNotes, Row::Scale, Row::Root, Row::Octave];

pub struct PadsApp {
    params: Arc<Params>,
    modbus: Arc<ModBus>,
    bus: Arc<PlayerBus>,
    notes: Option<Arc<NoteBus>>,
    route: NoteRoute,
    src: Vec<usize>,
    row: usize,
}

impl PadsApp {
    pub fn new(modbus: Arc<ModBus>, notes: Option<Arc<NoteBus>>, bus: Arc<PlayerBus>) -> Self {
        let src = outputs().iter().map(|n| modbus.declare_source(ID, n).expect("mod bus has room for the Pads outputs")).collect();
        // The route is the Notes cable: INTERNAL = follow the screen (the default).
        let (route, _out) = NoteRoute::new(notes.clone(), NAME, ID, true);
        PadsApp { params: Arc::new(Params::new()), modbus, bus, notes, route, src, row: 0 }
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for r in ROWS {
            rows.push(r);
            if r == Row::Plays {
                rows.extend((0..self.route.settings().len()).map(Row::InstSetting));
            }
        }
        rows
    }

    fn label(&self, r: Row) -> String {
        match r {
            Row::Plays => "Plays".into(),
            Row::InstSetting(i) => format!("  {}", self.route.settings().get(i).map_or(String::new(), |s| s.label.clone())),
            Row::PadNotes => "Pad notes".into(),
            Row::Scale => "Scale".into(),
            Row::Root => "Root".into(),
            Row::Octave => "Octave".into(),
        }
    }

    fn value(&self, r: Row) -> String {
        let p = &self.params;
        match r {
            Row::Plays => if self.route.route() == INTERNAL { "Follows screen".into() } else { self.route.label() },
            Row::InstSetting(i) => self.route.settings().get(i).map_or(String::new(), |s| s.value.clone()),
            Row::PadNotes => if p.pad_notes.load(Ordering::Relaxed) { "scale".into() } else { "off (gates only)".into() },
            Row::Scale => SCALE_TYPES[p.scale.load(Ordering::Relaxed) % SCALE_TYPES.len()].0.into(),
            Row::Root => kit::note_name(p.root.load(Ordering::Relaxed)).into(),
            Row::Octave => format!("{:+}", p.octave.load(Ordering::Relaxed)),
        }
    }

    fn edit(&mut self, r: Row, d: i32) {
        let p = &self.params;
        match r {
            Row::Plays => self.route.step(d),
            Row::InstSetting(i) => self.route.adjust(i, d),
            Row::PadNotes => p.pad_notes.store(!p.pad_notes.load(Ordering::Relaxed), Ordering::Relaxed),
            Row::Scale => p.scale.store((p.scale.load(Ordering::Relaxed) as i32 + d).rem_euclid(SCALE_TYPES.len() as i32) as usize, Ordering::Relaxed),
            Row::Root => p.root.store((p.root.load(Ordering::Relaxed) + d).rem_euclid(12), Ordering::Relaxed),
            Row::Octave => p.octave.store((p.octave.load(Ordering::Relaxed) + d).clamp(-3, 3), Ordering::Relaxed),
        }
    }

    fn reset(&mut self, r: Row) {
        let p = &self.params;
        match r {
            Row::Plays => self.route.reset(),
            Row::InstSetting(_) => {}
            Row::PadNotes => p.pad_notes.store(true, Ordering::Relaxed),
            Row::Scale => p.scale.store(1, Ordering::Relaxed),
            Row::Root => p.root.store(0, Ordering::Relaxed),
            Row::Octave => p.octave.store(0, Ordering::Relaxed),
        }
    }
}

impl App for PadsApp {
    fn hint(&self) -> String {
        "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} L1 + SELECT RESET".into()
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape as S;
        let p = &self.params;
        let mut shapes: Vec<S> = self.rows().into_iter().map(|r| match r {
            Row::Plays | Row::InstSetting(_) => S::Plain,
            Row::PadNotes => S::Toggle(p.pad_notes.load(Ordering::Relaxed)),
            Row::Scale => S::choice(p.scale.load(Ordering::Relaxed) % SCALE_TYPES.len(), SCALE_TYPES.len()),
            Row::Root => S::choice(p.root.load(Ordering::Relaxed).rem_euclid(12) as usize, 12),
            Row::Octave => S::choice((p.octave.load(Ordering::Relaxed) + 3).clamp(0, 6) as usize, 7),
        }).collect();
        crate::app::place_route_shapes(&mut shapes, &self.slint_rows(), &self.route.labelled_shapes());
        shapes
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows().iter().map(|r| (self.label(*r), self.value(*r), false)).collect()
    }
    fn slint_selected(&self) -> usize {
        self.row.min(self.rows().len() - 1)
    }
    fn tick(&mut self, input: &Input) {
        let rows = self.rows();
        if input.navigation_steps != 0 {
            self.row = (self.row as i32 + input.navigation_steps.signum()).clamp(0, rows.len() as i32 - 1) as usize;
        }
        let r = rows[self.row.min(rows.len() - 1)];
        if input.knob2 != 0 {
            self.edit(r, input.knob2.signum());
        }
        if input.knob2_press {
            self.reset(r);
        }
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        let bg = kit::rgb(10, 10, 12);
        let panel = kit::rgb(30, 30, 36);
        let ink = kit::rgb(255, 218, 138);
        let dim = kit::rgb(130, 130, 140);
        kit::clear(fb, bg);
        kit::text(fb, NAME, 12, 7, Size2::Medium, kit::WHITE, -1);
        let rows = self.rows();
        let sel = self.row.min(rows.len() - 1);
        let first = sel.saturating_sub(7).min(rows.len().saturating_sub(8));
        for (n, r) in rows.iter().enumerate().skip(first).take(8) {
            let y = 38 + (n - first) as i32 * 30;
            kit::round_rect(fb, 8, y, 230, 27, 6, if n == sel { kit::blend(panel, kit::WHITE, 0.18) } else { panel });
            kit::text(fb, &self.label(*r), 16, y + 7, Size2::Small, if n == sel { kit::WHITE } else { dim }, -1);
            let v: String = self.value(*r).chars().take(16).collect();
            kit::text(fb, &v, 230, y + 7, Size2::Small, ink, 1);
        }
        // The 16 pads as they are held, and what the hands are doing.
        for i in 0..16usize {
            let (x, y) = (260 + (i % 4) as i32 * 58, 40 + (i / 4) as i32 * 58);
            let on = self.bus.pad(i) > 0;
            kit::round_rect(fb, x, y, 52, 52, 8, if on { ink } else { panel });
            kit::text(fb, &format!("{}", i + 1), x + 26, y + 20, Size2::Small, if on { bg } else { dim }, 0);
        }
        let (jx, jy) = (self.bus.stick(0), self.bus.stick(1));
        kit::round_rect(fb, 500, 40, 120, 110, 8, panel);
        kit::circle(fb, 560 + (jx * 50.0) as i32, 95 - (jy * 45.0) as i32, 6, ink);
        for (s, x) in [(0usize, 500), (1, 570)] {
            let h = (self.bus.hand(s) * 100.0) as i32;
            kit::round_rect(fb, x, 160, 50, 110, 8, panel);
            kit::rect(fb, x + 6, 264 - h, 38, h.max(1), ink);
        }
        let gate = self.modbus.peek_source(self.src[1]) > 0.5;
        let note = (self.modbus.peek_source(self.src[0]) * 60.0 + 60.0).round() as i32;
        kit::text(fb, &format!("{}{}", kit::note_name(note), note / 12 - 1), 300, 285, Size2::Medium, if gate { ink } else { dim }, 0);
        kit::text(fb, if gate { "GATE" } else { "gate" }, 380, 290, Size2::Small, if gate { ink } else { dim }, -1);
        let _ = &self.notes;
        kit::footer(fb, "V/OCT GATE TRIG PAD 1-16 JOYSTICK HAND L R: PATCH THEM", panel, dim);
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let tap = self.notes.as_ref().map(|n| (n.tap("Keyboard"), NoteView::default()));
        Some(Box::new(PadsProcessor {
            bus: Arc::clone(&self.bus),
            params: Arc::clone(&self.params),
            modbus: Arc::clone(&self.modbus),
            src: self.src.clone(),
            voice: MonoVoice::new(),
            tap,
            fan: self.notes.as_ref().and_then(|n| n.fan_of(NAME).map(|f| FanOut::new(n.inboxes(), f))),
            gate_prev: false,
            trig_blocks: 0,
        }))
    }
}

struct PadsProcessor {
    bus: Arc<PlayerBus>,
    params: Arc<Params>,
    modbus: Arc<ModBus>,
    src: Vec<usize>,
    voice: MonoVoice,
    tap: Option<(Arc<NoteInbox>, NoteView)>,
    /// The other instruments the Notes cable plays (copies, MIDI Out): see `NoteFan`.
    fan: Option<FanOut>,
    gate_prev: bool,
    trig_blocks: u32,
}

impl AudioProcessor for PadsProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        // No locks, no allocation: atomics in, atomics out.
        let frames = (buffer.len() / channels.max(1)).max(1) as f32;
        let dt = frames / sample_rate.max(1.0);
        let mut held = [false; 128];
        // The same notes with their velocity, for the extra instruments the Notes cable fans out to.
        let mut vel = [0u8; 128];
        if self.params.pad_notes.load(Ordering::Relaxed) {
            for i in 0..16 {
                let p = self.bus.pad(i);
                if p > 0 {
                    let n = self.params.pad_note(i);
                    held[n] = true;
                    vel[n] = vel[n].max(p.min(127) as u8);
                }
            }
        }
        for (n, h) in held.iter_mut().enumerate() {
            let k = self.bus.key(n);
            if k > 0 {
                *h = true;
                vel[n] = vel[n].max(k.min(127) as u8);
            }
        }
        if let Some((inbox, view)) = self.tap.as_mut() {
            inbox.poll(view);
            for (n, (h, k)) in held.iter_mut().zip(view.keys.iter()).enumerate() {
                if *k > 0 {
                    *h = true;
                    vel[n] = vel[n].max(*k);
                }
            }
        }
        if let Some(fan) = self.fan.as_mut() {
            fan.sync(&vel);
        }
        let gate = self.voice.step(&held);
        if gate && !self.gate_prev {
            self.trig_blocks = ((TRIG_SECONDS / dt).ceil() as u32).max(2);
        }
        self.gate_prev = gate;
        let trig = self.trig_blocks > 0;
        self.trig_blocks = self.trig_blocks.saturating_sub(1);
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        let set = |i: usize, v: f32| self.modbus.set_source(self.src[i], v);
        set(0, voct_of(self.voice.note()));
        set(1, on(gate));
        set(2, on(trig));
        for i in 0..16 {
            set(3 + i, on(self.bus.pad(i) > 0));
        }
        set(19, self.bus.stick(0));
        set(20, self.bus.stick(1));
        set(21, self.bus.hand(0));
        set(22, self.bus.hand(1));
    }
}

/// Where the Pads node's Notes cable puts the pads, for `Routing::set_cable`:
/// `None` while it follows the screen, `Off` when it is cut, else the app it
/// is cabled to.
#[allow(dead_code)] // the Slint shell calls it
pub fn cable_target(notes: &NoteBus, apps: &[(String, Box<dyn App>)]) -> Option<crate::controller::performance::Target> {
    use crate::controller::performance::Target;
    let route = notes.sources().into_iter().find(|(n, _, _)| n == NAME)?.2.load(Ordering::Relaxed);
    match route {
        INTERNAL => None,
        crate::note_bus::NONE => Some(Target::Off),
        slot => {
            let name = notes.instruments().into_iter().find(|(s, _, _)| *s == slot).map(|(_, n, _)| n)?;
            Some(apps.iter().position(|(n, _)| *n == name).map_or(Target::Off, Target::Instrument))
        }
    }
}

/// Whether the Notes cable is still the default (following the screen).
#[allow(dead_code)] // the Slint shell calls it
pub fn follows_screen(notes: &NoteBus) -> bool {
    notes.sources().into_iter().find(|(n, _, _)| n == NAME).is_some_and(|(_, _, r)| r.load(Ordering::Relaxed) == INTERNAL)
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let bus = ctx.try_get::<PlayerBus>().unwrap_or_else(|| Arc::new(PlayerBus::new()));
    Box::new(PadsApp::new(ctx.get(), ctx.try_get(), bus))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> (PadsApp, Box<dyn AudioProcessor>, Arc<ModBus>, Arc<PlayerBus>, Arc<NoteBus>) {
        let modbus = Arc::new(ModBus::new());
        let notes = Arc::new(NoteBus::new());
        let bus = Arc::new(PlayerBus::new());
        let mut app = PadsApp::new(Arc::clone(&modbus), Some(Arc::clone(&notes)), Arc::clone(&bus));
        let p = app.audio_processor().unwrap();
        (app, p, modbus, bus, notes)
    }

    fn block(p: &mut Box<dyn AudioProcessor>) {
        let mut buf = vec![0.0f32; 1024];
        p.process(&mut buf, 2, 48_000.0);
    }

    fn out(modbus: &ModBus, name: &str) -> f32 {
        modbus.peek_source(modbus.source_index(name).unwrap())
    }

    fn press(bus: &PlayerBus, pads: &[usize], keys: &[usize]) {
        let mut i = Input::default();
        for p in pads {
            i.grid[*p] = true;
            i.pad_pressure[*p] = 0.8;
        }
        for k in keys {
            i.midi_keys.0[*k] = 100;
        }
        bus.publish(&i);
    }

    #[test]
    fn the_outputs_are_the_documented_set() {
        let names = outputs();
        assert_eq!(names.len(), 23);
        assert_eq!(names[0], "Pads: V/Oct");
        assert_eq!(names[3], "Pads: Pad 1");
        assert_eq!(names[22], "Pads: Hand R");
    }

    #[test]
    fn a_held_pad_is_a_gate_at_its_pitch_and_a_one_off_trig() {
        let (_app, mut p, m, bus, _) = rig();
        block(&mut p);
        assert_eq!(out(&m, "Pads: Gate"), 0.0);
        // Bottom-left pad (index 12) is the root: C3 = 48, a fourth... five octaves below +-5 V's top.
        press(&bus, &[12], &[]);
        block(&mut p);
        assert_eq!(out(&m, "Pads: Gate"), 1.0);
        assert_eq!(out(&m, "Pads: Pad 13"), 1.0);
        assert_eq!(out(&m, "Pads: Pad 1"), 0.0);
        assert!((out(&m, "Pads: V/Oct") - (48.0 - 60.0) / 60.0).abs() < 1e-6, "{}", out(&m, "Pads: V/Oct"));
        assert_eq!(out(&m, "Pads: Trig"), 1.0, "the pulse starts with the gate");
        // The pulse is at least two blocks and then ends while the gate stays up.
        block(&mut p);
        assert_eq!(out(&m, "Pads: Trig"), 1.0, "two blocks at least");
        block(&mut p);
        assert_eq!(out(&m, "Pads: Trig"), 0.0);
        assert_eq!(out(&m, "Pads: Gate"), 1.0);
        // Release: the gate drops and the pitch stays.
        press(&bus, &[], &[]);
        block(&mut p);
        assert_eq!(out(&m, "Pads: Gate"), 0.0);
        assert!((out(&m, "Pads: V/Oct") + 0.2).abs() < 1e-6);
    }

    #[test]
    fn the_newest_held_note_wins_and_release_falls_back() {
        let (_app, mut p, m, bus, _) = rig();
        press(&bus, &[], &[60]);
        block(&mut p);
        press(&bus, &[], &[60, 72]);
        block(&mut p);
        // 72 is an octave above middle C: +0.2.
        assert!((out(&m, "Pads: V/Oct") - 0.2).abs() < 1e-6);
        assert_eq!(out(&m, "Pads: Gate"), 1.0);
        press(&bus, &[], &[60, 72, 55]);
        block(&mut p);
        assert!((out(&m, "Pads: V/Oct") - (55.0 - 60.0) / 60.0).abs() < 1e-6, "the newest, 55");
        press(&bus, &[], &[60, 72]);
        block(&mut p);
        assert!((out(&m, "Pads: V/Oct") - 0.2).abs() < 1e-6, "let go of 55: back to the newest still held, 72");
        press(&bus, &[], &[60]);
        block(&mut p);
        assert!(out(&m, "Pads: V/Oct").abs() < 1e-6, "and then 60");
        // A second note while one is held does not fire the Trig again.
        for _ in 0..4 {
            block(&mut p);
        }
        press(&bus, &[], &[60, 64]);
        block(&mut p);
        assert_eq!(out(&m, "Pads: Trig"), 0.0, "legato");
    }

    #[test]
    fn the_stick_and_both_hands_are_continuous_outputs() {
        let (_app, mut p, m, bus, _) = rig();
        let mut i = Input::default();
        i.stick = [0.5, -0.25];
        i.hands = [0.9, 0.3];
        bus.publish(&i);
        block(&mut p);
        assert_eq!(out(&m, "Pads: Joystick X"), 0.5);
        assert_eq!(out(&m, "Pads: Joystick Y"), -0.25);
        assert_eq!(out(&m, "Pads: Hand L"), 0.9);
        assert_eq!(out(&m, "Pads: Hand R"), 0.3);
    }

    #[test]
    fn pad_notes_off_leaves_the_pads_to_their_gates_and_keyboard_app_notes_join_in() {
        let (mut app, mut p, m, bus, notes) = rig();
        app.params.pad_notes.store(false, Ordering::Relaxed);
        press(&bus, &[3], &[]);
        block(&mut p);
        assert_eq!(out(&m, "Pads: Pad 4"), 1.0, "the pad's own gate");
        assert_eq!(out(&m, "Pads: Gate"), 0.0, "but no note");
        // The Keyboard app plays a note on its own voices: the Pads node still hears it.
        let mut kb = notes.register_source("Keyboard");
        assert!(kb.internal());
        kb.note_on(67, 90);
        block(&mut p);
        assert_eq!(out(&m, "Pads: Gate"), 1.0);
        assert!((out(&m, "Pads: V/Oct") - 7.0 / 60.0).abs() < 1e-6);
        kb.note_off(67);
        block(&mut p);
        block(&mut p);
        assert_eq!(out(&m, "Pads: Gate"), 0.0);
    }

    #[test]
    fn the_notes_cable_follows_the_screen_until_it_is_rewired_and_resets() {
        let (mut app, _p, _m, _bus, notes) = rig();
        notes.declare_instrument("plaits", "Plaits");
        assert_eq!(app.route.route(), INTERNAL, "out of the box: follow the screen");
        assert_eq!(app.value(Row::Plays), "Follows screen");
        app.edit(Row::Plays, 1);
        assert_ne!(app.route.route(), INTERNAL);
        app.reset(Row::Plays);
        assert_eq!(app.route.route(), INTERNAL);
    }

    #[test]
    fn the_screen_follows_the_contract() {
        let (mut app, _p, _m, _bus, _) = rig();
        assert!(crate::contract::hint_problems(&app.hint()).is_empty(), "{:?}", crate::contract::hint_problems(&app.hint()));
        let mut fb = FrameBuffer::new();
        app.draw(&mut fb);
        let first = fb.panel_buffer().to_vec();
        app.tick(&Input { navigation_steps: 1, ..Default::default() });
        app.draw(&mut fb);
        assert_ne!(fb.panel_buffer(), &first[..], "the D-pad moves the selection");
        // Scale edit then L1 + select resets it.
        app.tick(&Input { knob2: 1, ..Default::default() });
        assert_eq!(app.value(Row::PadNotes), "off (gates only)");
        app.tick(&Input { knob2_press: true, ..Default::default() });
        assert_eq!(app.value(Row::PadNotes), "scale");
    }
}
