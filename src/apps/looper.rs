//! Looper: a one-button live looper. The audio input (or any app's output) is recorded into a loop that plays back
//! while you add layers to it.
//!
//! * One button (pad 1, the screen, or the Button gate): Empty -> Record -> Overdub -> Play -> Overdub -> ...
//!   Stop pauses and restarts the loop, Undo takes the newest layer away, Redo brings it back, Clear empties the
//!   looper. Half speed and Reverse play the whole loop slower (an octave down) and backwards, tape style.
//! * Multiply (pad 7): the loop is played and layered over again for as many cycles as you let it run; pressing
//!   Multiply once more closes it at the end of that cycle, so the loop is now N times as long and the older layers
//!   repeat inside it. Each layer keeps its own period, so nothing is copied.
//! * Layers: eight, each with its own place in the stereo field (Spread). Feedback scales the older layers each time
//!   the loop comes round while you overdub: below 100% the loop slowly fades under what you add.
//! * Sync: with the shared clock running, Beat or Bar makes recording start and end on the clock's grid, so the loop is
//!   a whole number of beats or bars long, and a stopped loop restarts in phase with the clock.
//! * Memory: all eight layers are allocated up front (20 seconds each at 48 kHz); the audio thread never allocates.
//!   The command flags between the interface and the audio thread are one atomic word.

use crate::app::{App, Input, RowShape, SlintExtra};
use crate::apps::kids_kit::{self as kit, Size2};
use crate::apps::voice_kit::{coef_for, hardware_input, publish, slew, step_source, Def, SourceReader, Table};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, BUS_FRAMES, NO_SOURCE};
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::{GateJack, ModBus};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const NAME: &str = "Looper";
pub const ID: &str = "looper";
const MAXL: usize = 8;
/// Frames per layer (20 s at 48 kHz).
const CAP: usize = 48_000 * 20;
const WCOLS: usize = 160;

const P_LEVEL: usize = 0;
const P_FEEDBACK: usize = 1;
const P_THRU: usize = 2;
const P_INPUT: usize = 3;
const P_SPREAD: usize = 4;
const P_SYNC: usize = 5;
const P_HALF: usize = 6;
const P_REVERSE: usize = 7;
const P_MIX: usize = 8;
const NP: usize = 9;

static DEFS: [Def; NP] = [
    Def { label: "Level", min: 0, max: 100, default: 100, step: 5, wrap: false },
    Def { label: "Feedback", min: 0, max: 100, default: 100, step: 5, wrap: false },
    Def { label: "Thru", min: 0, max: 100, default: 100, step: 5, wrap: false },
    Def { label: "Input level", min: 0, max: 200, default: 100, step: 5, wrap: false },
    Def { label: "Spread", min: 0, max: 100, default: 50, step: 5, wrap: false },
    Def { label: "Sync", min: 0, max: 2, default: 0, step: 1, wrap: true },
    Def { label: "Half speed", min: 0, max: 1, default: 0, step: 1, wrap: true },
    Def { label: "Reverse", min: 0, max: 1, default: 0, step: 1, wrap: true },
    Def { label: "Mix", min: 0, max: 100, default: 100, step: 5, wrap: false },
];
const SYNCS: [&str; 3] = ["Off", "Beat", "Bar"];

// Commands, one bit each.
const C_BUTTON: u32 = 1;
const C_STOP: u32 = 2;
const C_UNDO: u32 = 4;
const C_REDO: u32 = 8;
const C_CLEAR: u32 = 16;
const C_MULT: u32 = 32;

// States.
const S_EMPTY: u8 = 0;
const S_PEND_REC: u8 = 1;
const S_REC: u8 = 2;
const S_PEND_CLOSE: u8 = 3;
const S_OVERDUB: u8 = 4;
const S_PLAY: u8 = 5;
const S_STOP: u8 = 6;
const S_MULT: u8 = 7;
const STATE_NAMES: [&str; 8] = ["EMPTY", "WAITING", "RECORDING", "CLOSING", "OVERDUB", "PLAYING", "STOPPED", "MULTIPLY"];

/// Pad index to command: the top row is the transport, the second row the tape tricks.
const PADS: [(usize, u32); 6] = [(0, C_BUTTON), (1, C_STOP), (2, C_UNDO), (3, C_REDO), (6, C_MULT), (7, C_CLEAR)];
const PAD_HALF: usize = 4;
const PAD_REVERSE: usize = 5;

struct Shared {
    cmd: AtomicU32,
    state: AtomicU8,
    source: AtomicUsize,
    layers: AtomicU8,
    redo: AtomicU8,
    pos: AtomicF32,
    loop_secs: AtomicF32,
    loop_beats: AtomicF32,
    wraps: AtomicU32,
    wave: [AtomicF32; WCOLS],
    in_level: AtomicF32,
    out_level: AtomicF32,
}

pub struct LooperApp {
    t: Arc<Table<NP>>,
    sh: Arc<Shared>,
    bus: Arc<AudioBus>,
    own: usize,
    clock: Arc<Clock>,
    mixer_gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    mix_cv: Arc<AtomicF32>,
    fb_cv: Arc<AtomicF32>,
    button_gate: GateJack,
    undo_gate: GateJack,
    bus_out: Arc<Mutex<Vec<f32>>>,
    src: [usize; 3],
    modbus: Arc<ModBus>,
    last_wraps: u32,
    trig_ticks: u8,
    prev_pads: [bool; 16],
    menu: bool,
    row: usize,
    taken: bool,
    down: bool,
}

impl LooperApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, clock: Arc<Clock>) -> Self {
        let bus_out = bus.register(NAME);
        let own = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        let mixer_gain = mixer.register(NAME, &modbus);
        let names = ["Phase", "Recording", "Loop Start"];
        let src = std::array::from_fn(|i| modbus.declare_source(ID, &format!("{NAME}: {}", names[i])).unwrap_or(usize::MAX));
        LooperApp {
            t: Arc::new(Table::new(&DEFS)),
            sh: Arc::new(Shared {
                cmd: AtomicU32::new(0),
                state: AtomicU8::new(S_EMPTY),
                source: AtomicUsize::new(NO_SOURCE),
                layers: AtomicU8::new(0),
                redo: AtomicU8::new(0),
                pos: AtomicF32::new(0.0),
                loop_secs: AtomicF32::new(0.0),
                loop_beats: AtomicF32::new(0.0),
                wraps: AtomicU32::new(0),
                wave: std::array::from_fn(|_| AtomicF32::new(0.0)),
                in_level: AtomicF32::new(0.0),
                out_level: AtomicF32::new(0.0),
            }),
            bus,
            own,
            clock,
            mixer_gain,
            mix_cv: modbus.register("Looper: Mix"),
            fb_cv: modbus.register("Looper: Feedback"),
            button_gate: GateJack::register(&modbus, "Looper: Button"),
            undo_gate: GateJack::register(&modbus, "Looper: Undo"),
            bus_out,
            src,
            modbus,
            last_wraps: 0,
            trig_ticks: 0,
            prev_pads: [false; 16],
            menu: false,
            row: 0,
            taken: false,
            down: false,
        }
    }

    fn send(&self, c: u32) {
        self.sh.cmd.fetch_or(c, Ordering::AcqRel);
    }

    fn source_name(&self) -> String {
        let s = self.sh.source.load(Ordering::Relaxed);
        if s == NO_SOURCE { "Audio input".into() } else { self.bus.source_name(s) }
    }

    fn show(&self, i: usize) -> String {
        let v = self.t.get(i);
        match i {
            P_SYNC => SYNCS[v as usize % 3].into(),
            P_HALF | P_REVERSE => (if v == 1 { "On" } else { "Off" }).into(),
            _ => format!("{v}%"),
        }
    }

    fn edit(&mut self, row: usize, d: i32) {
        if row == 0 {
            let cur = self.sh.source.load(Ordering::Relaxed);
            self.sh.source.store(step_source(&self.bus, cur, d, &[self.own]), Ordering::Relaxed);
        } else if row <= NP {
            self.t.nudge(row - 1, d);
        }
    }

    fn state(&self) -> u8 {
        self.sh.state.load(Ordering::Relaxed)
    }

    /// The loop view as the Rove screen's data (the flavoured Looper draws a reel-to-reel deck from it): the state,
    /// the take's envelope with the playhead, the layer lamps, the output level and the four knobs, all real.
    fn rove_extra(&self) -> SlintExtra {
        let st = self.state();
        let nl = (self.sh.layers.load(Ordering::Relaxed) as usize).min(MAXL);
        let secs = self.sh.loop_secs.get();
        let beats = self.sh.loop_beats.get();
        let info = if st == S_EMPTY { "READY".to_string() } else if beats > 0.0 { format!("{secs:.2} s   {beats:.0} beats") } else { format!("{secs:.2} s") };
        let mut tags = vec![format!("sync {}", SYNCS[self.t.get(P_SYNC) as usize % 3])];
        if self.t.get(P_HALF) == 1 {
            tags.push("HALF".into());
        }
        if self.t.get(P_REVERSE) == 1 {
            tags.push("REVERSE".into());
        }
        let curve: Vec<[f32; 2]> = (0..WCOLS).map(|c| [c as f32 / (WCOLS - 1) as f32, (self.sh.wave[c].get() * 1.6).clamp(0.0, 1.0)]).collect();
        let head = if st != S_EMPTY && st != S_REC { self.sh.pos.get().clamp(0.0, 1.0) } else { -1.0 };
        let dial = |row: usize| crate::app::PlayDial {
            label: DEFS[row].label.to_string(),
            value: self.show(row),
            norm: self.t.get(row) as f32 / DEFS[row].max.max(1) as f32,
            knob: if row == P_LEVEL || row == P_FEEDBACK { 2 } else { 0 },
        };
        let out = self.sh.out_level.get().clamp(0.0, 1.0);
        SlintExtra::Rove(crate::app::RoveExtra {
            graph: 33,
            curve,
            curve_hi: [head, -1.0],
            kicker: format!("INPUT  {}", self.source_name()),
            title: STATE_NAMES[st as usize % 8].to_string(),
            tag_left: info,
            tag_right: tags.join("  /  "),
            leds: (0..MAXL).map(|i| if i < nl { 0x7B_D88A } else { 0x2A_2A2A }).collect(),
            led_active: nl as i32 - 1,
            dials: [P_LEVEL, P_FEEDBACK, P_THRU, P_MIX].into_iter().map(dial).collect(),
            footer: "BUTTON: REC / OVERDUB / PLAY  \u{B7}  PADS: STOP UNDO REDO  HALF REV  MULT CLEAR".into(),
            level: out,
            level_text: format!("{:.0}%", out * 100.0),
            picture_height: 70,
            surface: true,
            ..Default::default()
        })
    }

    fn screen(&self, fb: &mut FrameBuffer) {
        let (bg, panel, dim) = (kit::rgb(10, 12, 16), kit::rgb(30, 34, 44), kit::rgb(130, 138, 156));
        let st = self.state();
        let colour = match st {
            S_REC | S_PEND_CLOSE => kit::rgb(255, 70, 70),
            S_OVERDUB | S_MULT => kit::rgb(255, 170, 60),
            S_PLAY => kit::rgb(90, 235, 140),
            S_PEND_REC => kit::rgb(255, 220, 90),
            _ => dim,
        };
        kit::clear(fb, bg);
        kit::text(fb, "LOOPER", 12, 7, Size2::Medium, kit::WHITE, -1);
        let sync = SYNCS[self.t.get(P_SYNC) as usize % 3];
        let mut tags = vec![format!("sync {sync}")];
        if self.t.get(P_HALF) == 1 {
            tags.push("HALF".into());
        }
        if self.t.get(P_REVERSE) == 1 {
            tags.push("REVERSE".into());
        }
        kit::text(fb, &tags.join("  /  "), WIDTH as i32 - 12, 10, Size2::Small, dim, 1);
        kit::text(fb, &format!("INPUT  {}", self.source_name()), 12, 34, Size2::Small, dim, -1);
        kit::text(fb, STATE_NAMES[st as usize % 8], 320, 52, Size2::Large, colour, 0);
        // The loop: waveform, with the playhead.
        let (x0, x1, mid) = (30, WIDTH as i32 - 30, 168);
        kit::round_rect(fb, x0 - 6, mid - 62, x1 - x0 + 12, 124, 6, panel);
        let w = (x1 - x0) as f32 / WCOLS as f32;
        for c in 0..WCOLS {
            let v = (self.sh.wave[c].get() * 1.6).clamp(0.0, 1.0);
            let h = ((v * 56.0) as i32).max(1);
            kit::rect(fb, x0 + (c as f32 * w) as i32, mid - h, (w as i32).max(1), h * 2, kit::blend(panel, colour, 0.35 + 0.65 * v));
        }
        if st != S_EMPTY && st != S_REC {
            let x = x0 + (self.sh.pos.get().clamp(0.0, 1.0) * (x1 - x0) as f32) as i32;
            kit::rect(fb, x, mid - 60, 3, 120, kit::WHITE);
        }
        let secs = self.sh.loop_secs.get();
        let beats = self.sh.loop_beats.get();
        let info = if st == S_EMPTY { "press the button to record".to_string() } else if beats > 0.0 { format!("{secs:.2} s   {beats:.0} beats") } else { format!("{secs:.2} s") };
        kit::text(fb, &info, 320, 238, Size2::Small, kit::WHITE, 0);
        // Layers.
        let nl = self.sh.layers.load(Ordering::Relaxed) as usize;
        let redo = self.sh.redo.load(Ordering::Relaxed) as usize;
        for i in 0..MAXL {
            let c = if i < nl { kit::blend(colour, kit::WHITE, 0.15 * i as f32 / MAXL as f32) } else if i < nl + redo { kit::blend(panel, dim, 0.5) } else { panel };
            kit::round_rect(fb, 200 + i as i32 * 28, 258, 22, 14, 3, c);
        }
        kit::text(fb, "LAYERS", 190, 261, Size2::Small, dim, 1);
        for (k, (label, v, c)) in [("IN", self.sh.in_level.get(), kit::rgb(120, 200, 255)), ("OUT", self.sh.out_level.get(), colour)].into_iter().enumerate() {
            let y = 286 + k as i32 * 16;
            kit::text(fb, label, 40, y, Size2::Small, dim, -1);
            kit::round_rect(fb, 80, y + 1, 500, 9, 3, panel);
            kit::round_rect(fb, 80, y + 1, ((500.0 * v.clamp(0.0, 1.0)) as i32).max(6), 9, 3, c);
        }
        kit::footer(fb, "BUTTON: REC / OVERDUB / PLAY  -  PADS: STOP UNDO REDO  HALF REV  MULT CLEAR", panel, dim);
        let _ = HEIGHT;
    }
}

impl App for LooperApp {
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        !self.menu
    }
    fn needs_background_audio(&self) -> bool {
        self.state() != S_EMPTY
    }
    /// A loop that is playing (or being overdubbed / multiplied) keeps playing when you leave the app.
    fn self_running(&self) -> bool {
        matches!(self.state(), S_PLAY | S_OVERDUB | S_MULT)
    }
    /// What audio input `port` listens to now (`None`: no such port; `Some(None)`: nothing).
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port == 0).then(|| crate::audio_bus::source_opt(self.sh.source.load(Ordering::Relaxed)))
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 {
            return false;
        }
        self.sh.source.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        true
    }
    fn hint(&self) -> String {
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} R1 LOOP VIEW".into()
        } else {
            "TAP OR PAD 1 LOOPS \u{B7} PADS STOP UNDO REDO \u{B7} \u{25C0}\u{25B6} FEEDBACK L1 LEVEL \u{B7} R1 MENU".into()
        }
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut rows = vec![("Input".to_string(), self.source_name(), false)];
        rows.extend((0..NP).map(|i| (DEFS[i].label.to_string(), self.show(i), false)));
        rows
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let mut shapes = vec![crate::apps::voice_kit::source_shape(&self.bus, self.sh.source.load(Ordering::Relaxed), &[self.own])];
        shapes.extend((0..NP).map(|i| match i {
            P_SYNC | P_HALF | P_REVERSE => self.t.choice(i),
            _ => self.t.slider(i),
        }));
        shapes
    }
    fn slint_selected(&self) -> usize {
        self.row
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        self.edit(index, delta);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.menu {
            return SlintExtra::None;
        }
        self.rove_extra()
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.down = false;
            return;
        }
        if !self.down && !self.menu {
            self.send(C_BUTTON);
        }
        self.down = true;
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        self.t.params(&[], |i| self.show(i))
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        self.t.restore(saved);
    }
    fn tick(&mut self, input: &Input) {
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        for (p, c) in PADS {
            if input.grid[p] && !self.prev_pads[p] {
                self.send(c);
            }
        }
        for (p, row) in [(PAD_HALF, P_HALF), (PAD_REVERSE, P_REVERSE)] {
            if input.grid[p] && !self.prev_pads[p] {
                self.t.nudge(row, 1);
            }
        }
        self.prev_pads = input.grid;
        if self.menu {
            if input.navigation_steps != 0 {
                self.row = (self.row as i32 + input.navigation_steps.signum()).clamp(0, NP as i32) as usize;
            }
            if input.knob2 != 0 {
                self.edit(self.row, input.knob2.signum());
            }
            if input.knob2_press && self.row >= 1 {
                self.t.reset(self.row - 1);
            }
        } else {
            if input.dial1() != 0 {
                self.t.nudge(P_LEVEL, input.dial1().signum());
            }
            if input.dial2() != 0 {
                self.t.nudge(P_FEEDBACK, input.dial2().signum());
            }
        }
        // The jacks in: the Button gate presses the button, the Undo gate undoes.
        if self.button_gate.poll() {
            self.send(C_BUTTON);
        }
        if self.undo_gate.poll() {
            self.send(C_UNDO);
        }
        // The jacks out.
        let wraps = self.sh.wraps.load(Ordering::Relaxed);
        if wraps != self.last_wraps {
            self.last_wraps = wraps;
            self.trig_ticks = 3;
        }
        let st = self.state();
        let rec = matches!(st, S_REC | S_PEND_CLOSE | S_OVERDUB | S_MULT);
        let out = [self.sh.pos.get(), if rec { 1.0 } else { 0.0 }, if self.trig_ticks > 0 { 1.0 } else { 0.0 }];
        self.trig_ticks = self.trig_ticks.saturating_sub(1);
        for (s, v) in self.src.iter().zip(out) {
            if *s != usize::MAX {
                self.modbus.set_source(*s, v);
            }
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        self.screen(fb);
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        Some(Box::new(Proc {
            t: Arc::clone(&self.t),
            sh: Arc::clone(&self.sh),
            clock: Arc::clone(&self.clock),
            reader: SourceReader::new(Arc::clone(&self.bus)),
            hw: hardware_input(&self.bus),
            in_buf: Vec::with_capacity(BUS_FRAMES),
            pre: vec![0.0; BUS_FRAMES],
            gain: (Arc::clone(&self.mixer_gain.0), Arc::clone(&self.mixer_gain.1)),
            mix_cv: Arc::clone(&self.mix_cv),
            fb_cv: Arc::clone(&self.fb_cv),
            bus_out: Arc::clone(&self.bus_out),
            layers: (0..MAXL).map(|_| vec![0.0f32; CAP]).collect(),
            period: [0; MAXL],
            lenb: [0; MAXL],
            lg: [1.0; MAXL],
            nl: 0,
            redo: 0,
            loop_len: 0,
            pos: 0.0,
            spd: 1.0,
            rec_n: 0,
            state: S_EMPTY,
            dirty: false,
            last_idx: usize::MAX,
            mult_base: 0,
            mult_closing: false,
            mult_armed: false,
            pending_cells: 0.0,
            cell_phase: i64::MIN,
            wave_tick: 0,
            wave_dirty: false,
            wraps: 0,
        }))
    }
}

struct Proc {
    t: Arc<Table<NP>>,
    sh: Arc<Shared>,
    clock: Arc<Clock>,
    reader: SourceReader,
    hw: usize,
    in_buf: Vec<f32>,
    pre: Vec<f32>,
    gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    mix_cv: Arc<AtomicF32>,
    fb_cv: Arc<AtomicF32>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    layers: Vec<Vec<f32>>,
    /// Frames each layer repeats after.
    period: [usize; MAXL],
    /// The loop length before the layer was added (what undo goes back to).
    lenb: [usize; MAXL],
    lg: [f32; MAXL],
    nl: usize,
    redo: usize,
    loop_len: usize,
    pos: f64,
    spd: f32,
    rec_n: usize,
    state: u8,
    /// Whether the layer being overdubbed has anything in it.
    dirty: bool,
    last_idx: usize,
    mult_base: usize,
    mult_closing: bool,
    mult_armed: bool,
    pending_cells: f64,
    cell_phase: i64,
    wave_tick: u32,
    wave_dirty: bool,
    wraps: u32,
}

impl Proc {
    fn publish_state(&self, sr: f32) {
        self.sh.state.store(self.state, Ordering::Relaxed);
        self.sh.layers.store(self.nl as u8, Ordering::Relaxed);
        self.sh.redo.store(self.redo as u8, Ordering::Relaxed);
        let len = if self.state == S_REC || self.state == S_PEND_CLOSE { self.rec_n } else { self.loop_len };
        self.sh.loop_secs.set(len as f32 / sr);
        let snap = self.clock.snap();
        let beats = if snap.running && len > 0 { len as f32 / sr * snap.bpm / 60.0 } else { 0.0 };
        self.sh.loop_beats.set(if self.t.get(P_SYNC) > 0 { beats.round() } else { 0.0 });
        let phase = if matches!(self.state, S_EMPTY | S_PEND_REC) {
            0.0
        } else if self.state == S_MULT {
            (self.pos / (self.mult_base.max(1) as f64)).fract() as f32
        } else {
            (self.pos / self.loop_len.max(1) as f64) as f32
        };
        self.sh.pos.set(phase.clamp(0.0, 1.0));
    }

    fn zero(&mut self, layer: usize, upto: usize) {
        let n = upto.min(CAP);
        self.layers[layer][..n].fill(0.0);
    }

    /// Starts a fresh overdub layer on top of the loop.
    fn push_layer(&mut self) {
        if self.nl < MAXL {
            let l = self.nl;
            self.zero(l, self.loop_len);
            self.lenb[l] = self.loop_len;
            self.period[l] = self.loop_len;
            self.lg[l] = 1.0;
            self.nl += 1;
            self.redo = 0;
        }
        // With all eight in use the top layer simply goes on collecting.
        self.dirty = false;
        self.last_idx = usize::MAX;
    }

    fn clear_all(&mut self) {
        self.state = S_EMPTY;
        self.nl = 0;
        self.redo = 0;
        self.loop_len = 0;
        self.rec_n = 0;
        self.pos = 0.0;
        self.mult_closing = false;
        self.mult_armed = false;
        self.dirty = false;
        self.lg = [1.0; MAXL];
        self.rebuild_wave();
    }

    fn undo(&mut self) {
        match self.state {
            S_OVERDUB => {
                if self.dirty {
                    let top = self.nl - 1;
                    self.zero(top, self.loop_len);
                    self.dirty = false;
                } else if self.nl <= 2 {
                    self.clear_all();
                } else {
                    // Drop the empty layer, and the one before it becomes the one being redone.
                    self.nl -= 1;
                    let top = self.nl - 1;
                    self.loop_len = self.lenb[top + 1].max(1);
                    self.zero(top, self.loop_len);
                    self.lg[top] = 1.0;
                    self.redo = 0;
                    self.dirty = false;
                    self.pos %= self.loop_len as f64;
                }
            }
            S_PLAY | S_STOP => {
                if self.nl <= 1 {
                    self.clear_all();
                } else {
                    self.nl -= 1;
                    self.redo += 1;
                    self.loop_len = self.lenb[self.nl].max(1);
                    self.pos %= self.loop_len as f64;
                }
            }
            _ => {}
        }
        self.wave_dirty = true;
    }

    fn redo_layer(&mut self) {
        if matches!(self.state, S_PLAY | S_STOP) && self.redo > 0 && self.nl < MAXL {
            self.loop_len = self.period[self.nl].max(1);
            self.nl += 1;
            self.redo -= 1;
            self.pos %= self.loop_len as f64;
            self.wave_dirty = true;
        }
    }

    fn close_first_loop(&mut self, sr: f32) {
        self.loop_len = self.rec_n.max(64);
        self.period[0] = self.loop_len;
        self.lenb[0] = self.loop_len;
        self.lg[0] = 1.0;
        self.nl = 1;
        self.redo = 0;
        self.pos = 0.0;
        self.state = S_OVERDUB;
        self.push_layer();
        self.wave_dirty = true;
        let _ = sr;
    }

    fn grid_beats(&self) -> f64 {
        match self.t.get(P_SYNC) {
            1 => 1.0,
            2 => self.clock.bar_beats(),
            _ => 0.0,
        }
    }

    fn button(&mut self, synced: bool, sr: f32) {
        match self.state {
            S_EMPTY => {
                if synced {
                    self.state = S_PEND_REC;
                } else {
                    self.begin_record();
                }
            }
            S_PEND_REC => self.state = S_EMPTY,
            S_REC => {
                if synced {
                    self.state = S_PEND_CLOSE;
                } else {
                    self.close_first_loop(sr);
                }
            }
            S_OVERDUB => self.state = S_PLAY,
            S_PLAY => {
                self.push_layer();
                self.state = S_OVERDUB;
            }
            S_STOP => {
                self.restart_play();
                self.state = S_PLAY;
            }
            S_MULT => self.mult_closing = true,
            _ => {}
        }
    }

    fn begin_record(&mut self) {
        self.zero(0, CAP);
        self.rec_n = 0;
        self.state = S_REC;
        self.nl = 0;
        self.redo = 0;
        self.lg = [1.0; MAXL];
    }

    /// A stopped loop starts again from its beginning, or, with sync on, in phase with the clock.
    fn restart_play(&mut self) {
        self.pos = 0.0;
        let snap = self.clock.snap();
        if self.t.get(P_SYNC) > 0 && snap.running && self.loop_len > 0 {
            // frames per beat from the loop itself: loop_len holds a whole number of beats.
            let loop_beats = (self.loop_len as f64 * snap.bpm as f64 / 60.0 / 48_000.0).round().max(1.0);
            let fpb = self.loop_len as f64 / loop_beats;
            self.pos = (snap.beat % loop_beats) * fpb;
        }
    }

    fn stop_toggle(&mut self) {
        match self.state {
            S_PLAY | S_OVERDUB => self.state = S_STOP,
            S_STOP => {
                self.restart_play();
                self.state = S_PLAY;
            }
            _ => {}
        }
    }

    fn start_multiply(&mut self) {
        if self.nl >= MAXL || self.loop_len == 0 {
            return;
        }
        let l = self.nl;
        self.zero(l, CAP);
        self.mult_base = self.loop_len;
        self.lenb[l] = self.loop_len;
        self.period[l] = CAP;
        self.lg[l] = 1.0;
        self.nl += 1;
        self.redo = 0;
        self.pos = 0.0;
        self.dirty = false;
        self.mult_closing = false;
        self.last_idx = usize::MAX;
        self.state = S_MULT;
    }

    fn close_multiply(&mut self, cycles: usize) {
        let new_len = (cycles.max(1) * self.mult_base).min(CAP);
        self.loop_len = new_len;
        let top = self.nl - 1;
        self.period[top] = new_len;
        self.pos = 0.0;
        self.mult_closing = false;
        self.state = S_PLAY;
        self.wave_dirty = true;
    }

    fn command(&mut self, c: u32, synced: bool, sr: f32) {
        if c & C_CLEAR != 0 {
            self.clear_all();
            return;
        }
        if c & C_BUTTON != 0 {
            self.button(synced, sr);
        }
        if c & C_UNDO != 0 {
            self.undo();
        }
        if c & C_REDO != 0 {
            self.redo_layer();
        }
        if c & C_STOP != 0 {
            self.stop_toggle();
        }
        if c & C_MULT != 0 {
            match self.state {
                S_PLAY | S_OVERDUB => self.mult_armed = true,
                S_MULT => self.mult_closing = true,
                _ => {}
            }
        }
    }

    /// The loop as the screen shows it: the peak of the mix in each column.
    fn rebuild_wave(&mut self) {
        let recording = self.state == S_REC || self.state == S_PEND_CLOSE;
        let (window, nl) = if recording { (self.rec_n.max(96_000), 1) } else { (self.loop_len.max(1), self.nl) };
        for c in 0..WCOLS {
            let a = c * window / WCOLS;
            let b = ((c + 1) * window / WCOLS).max(a + 1);
            let step = ((b - a) / 24).max(1);
            let mut peak = 0.0f32;
            let mut j = a;
            while j < b {
                let mut s = 0.0;
                if recording {
                    if j < self.rec_n {
                        s = self.layers[0][j];
                    }
                } else {
                    for i in 0..nl {
                        s += self.layers[i][j % self.period[i].max(1)] * self.lg[i];
                    }
                }
                peak = peak.max(s.abs());
                j += step;
            }
            self.sh.wave[c].set(peak);
        }
        self.wave_dirty = false;
    }
}

impl AudioProcessor for Proc {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        buffer.fill(0.0);
        let channels = channels.max(1);
        let frames = (buffer.len() / channels).min(self.pre.len());
        if frames == 0 || !sr.is_finite() || sr < 8000.0 {
            return;
        }
        let src = self.sh.source.load(Ordering::Relaxed);
        let src = if src == NO_SOURCE { self.hw } else { src };
        let mut in_buf = std::mem::take(&mut self.in_buf);
        in_buf.clear();
        in_buf.extend_from_slice(self.reader.read(src));

        let t = Arc::clone(&self.t);
        let snap = self.clock.snap();
        let grid = self.grid_beats();
        let synced = grid > 0.0 && snap.running;
        // The audio bus carries the loop at the app's own Level with the Mixer fader at unity (`own_level`).
        let own_level = (t.get(P_LEVEL) as f32 / 100.0).clamp(0.0, 1.5);
        let level = own_level * (self.gain.0.get() + self.gain.1.get()).clamp(0.0, 1.0);
        // Mix: how much of the loop is heard against what comes straight through (Thru).
        let mix = (t.get(P_MIX) as f32 / 100.0 + self.mix_cv.get()).clamp(0.0, 1.0);
        let feedback = (t.get(P_FEEDBACK) as f32 / 100.0 + self.fb_cv.get()).clamp(0.0, 1.0);
        let thru = t.get(P_THRU) as f32 / 100.0;
        let in_gain = t.get(P_INPUT) as f32 / 100.0;
        let spread = t.get(P_SPREAD) as f32 / 100.0;
        let target = (if t.get(P_HALF) == 1 { 0.5 } else { 1.0 }) * (if t.get(P_REVERSE) == 1 && self.state != S_MULT { -1.0 } else { 1.0 });
        let c_spd = coef_for(0.05, sr);
        let mut pan_l = [0.0f32; MAXL];
        let mut pan_r = [0.0f32; MAXL];
        for i in 0..MAXL {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let amount = if i == 0 { 0.0 } else { 0.35 + 0.65 * (i as f32 / (MAXL - 1) as f32) };
            let (l, r) = kit::pan_gains(side * amount * spread);
            pan_l[i] = l;
            pan_r[i] = r;
        }

        let cmd = self.sh.cmd.swap(0, Ordering::AcqRel);
        // A command that arrives with the block acts at its first frame (the grid decides the start of a synced record).
        if cmd != 0 {
            self.command(cmd, synced, sr);
        }
        // The grid cell the last frame was in is remembered across blocks, so a bar line that falls exactly on a block's
        // first frame is still seen.
        if !synced {
            self.cell_phase = i64::MIN;
        } else if self.cell_phase == i64::MIN {
            self.cell_phase = (snap.beat / grid).floor() as i64;
        }
        let (mut in_peak, mut out_peak) = (0.0f32, 0.0f32);

        for n in 0..frames {
            let x = in_buf.get(n).copied().unwrap_or(0.0) * in_gain;
            in_peak = in_peak.max(x.abs());

            // The grid: record starts and ends on a cell boundary.
            if synced {
                let c = (snap.beat_at(n, sr) / grid).floor() as i64;
                if c != self.cell_phase {
                    self.cell_phase = c;
                    match self.state {
                        S_PEND_REC => self.begin_record(),
                        S_PEND_CLOSE => self.close_first_loop(sr),
                        _ => {}
                    }
                }
            } else if matches!(self.state, S_PEND_REC | S_PEND_CLOSE) {
                // The clock stopped while waiting: do it now.
                if self.state == S_PEND_REC {
                    self.begin_record();
                } else {
                    self.close_first_loop(sr);
                }
            }

            slew(&mut self.spd, target, c_spd);
            let (mut l, mut r) = (x * thru, x * thru);
            match self.state {
                S_REC | S_PEND_CLOSE => {
                    if self.rec_n < CAP {
                        self.layers[0][self.rec_n] = x;
                        self.rec_n += 1;
                    }
                    if self.rec_n >= CAP {
                        self.close_first_loop(sr);
                    }
                }
                S_OVERDUB | S_PLAY | S_STOP | S_MULT => {
                    if self.state != S_STOP && self.nl > 0 {
                        let idx = self.pos as usize;
                        let frac = (self.pos - idx as f64) as f32;
                        let (mut sl, mut sr_) = (0.0f32, 0.0f32);
                        for i in 0..self.nl {
                            let p = self.period[i].max(1);
                            let a = self.layers[i][idx % p];
                            let b = self.layers[i][(idx + 1) % p];
                            let s = (a + (b - a) * frac) * self.lg[i];
                            sl += s * pan_l[i];
                            sr_ += s * pan_r[i];
                        }
                        l += sl * 1.4 * mix;
                        r += sr_ * 1.4 * mix;
                        if matches!(self.state, S_OVERDUB | S_MULT) && idx != self.last_idx {
                            self.last_idx = idx;
                            let top = self.nl - 1;
                            self.layers[top][idx.min(CAP - 1)] += x;
                            if x.abs() > 1e-4 {
                                self.dirty = true;
                            }
                        }
                        // Advance.
                        let before = self.pos;
                        self.pos += self.spd as f64;
                        if self.state == S_MULT {
                            let base = self.mult_base.max(1) as f64;
                            let limit = ((CAP / self.mult_base.max(1)).max(1) * self.mult_base.max(1)) as f64;
                            let crossed = (self.pos / base).floor() > (before / base).floor();
                            if self.pos >= limit {
                                self.close_multiply(CAP / self.mult_base.max(1));
                            } else if crossed && self.mult_closing {
                                let cycles = (self.pos / base).floor() as usize;
                                self.close_multiply(cycles);
                            }
                        } else {
                            let len = self.loop_len.max(1) as f64;
                            let mut wrapped = false;
                            while self.pos >= len {
                                self.pos -= len;
                                wrapped = true;
                            }
                            while self.pos < 0.0 {
                                self.pos += len;
                                wrapped = true;
                            }
                            if wrapped {
                                self.wraps = self.wraps.wrapping_add(1);
                                self.sh.wraps.store(self.wraps, Ordering::Relaxed);
                                if self.state == S_OVERDUB && feedback < 0.9999 && self.nl > 1 {
                                    for i in 0..self.nl - 1 {
                                        self.lg[i] *= feedback;
                                    }
                                    self.wave_dirty = true;
                                }
                                if self.mult_armed && matches!(self.state, S_PLAY | S_OVERDUB) {
                                    self.mult_armed = false;
                                    self.start_multiply();
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
            self.pre[n] = ((l * own_level).clamp(-4.0, 4.0) + (r * own_level).clamp(-4.0, 4.0)) * 0.5;
            let (l, r) = ((l * level).clamp(-4.0, 4.0), (r * level).clamp(-4.0, 4.0));
            out_peak = out_peak.max(l.abs()).max(r.abs());
            let frame = &mut buffer[n * channels..(n + 1) * channels];
            if channels == 1 {
                frame[0] = (l + r) * 0.5;
            } else {
                frame[0] = l;
                frame[1] = r;
            }
        }
        publish(&self.bus_out, &self.pre[..frames]);
        self.clock.recording.store(matches!(self.state, S_REC | S_PEND_CLOSE | S_OVERDUB | S_MULT), Ordering::Relaxed);
        self.wave_tick = self.wave_tick.wrapping_add(1);
        if self.state == S_REC || self.state == S_PEND_CLOSE || ((self.state == S_OVERDUB || self.state == S_MULT) && self.wave_tick % 4 == 0) || self.wave_dirty {
            self.rebuild_wave();
        }
        self.publish_state(sr);
        self.sh.in_level.set(in_peak.min(1.0));
        self.sh.out_level.set(out_peak.min(1.0));
        self.in_buf = in_buf;
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(LooperApp::new(ctx.get(), ctx.get(), ctx.get(), Clock::shared()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;
    const BLOCK: usize = 480;

    struct Rig {
        app: LooperApp,
        modbus: Arc<ModBus>,
        clock: Arc<Clock>,
        feed: Arc<Mutex<Vec<f32>>>,
        proc: Box<dyn AudioProcessor>,
        t: f32,
    }

    fn rig() -> Rig {
        let modbus = Arc::new(ModBus::new());
        let bus = Arc::new(AudioBus::new());
        let feed = bus.register("Test Input");
        let clock = Arc::new(Clock::new());
        let mut app = LooperApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::clone(&bus), Arc::clone(&clock));
        app.set_audio_input(0, bus.index_of("Test Input"));
        let proc = app.audio_processor().unwrap();
        Rig { app, modbus, clock, feed, proc, t: 0.0 }
    }

    impl Rig {
        fn press(&mut self, pad: usize) {
            let mut i = Input::default();
            i.grid[pad] = true;
            self.app.tick(&i);
            self.app.tick(&Input::default());
        }
        /// `secs` seconds of input `f(sample number)`; returns the left channel.
        fn run(&mut self, secs: f32, f: &dyn Fn(f32) -> f32) -> Vec<f32> {
            let blocks = (secs * SR / BLOCK as f32).round() as usize;
            let mut all = Vec::with_capacity(blocks * BLOCK);
            let mut out = vec![0.0f32; BLOCK * 2];
            for _ in 0..blocks {
                *self.feed.lock().unwrap() = (0..BLOCK).map(|i| f(self.t + i as f32)).collect();
                self.t += BLOCK as f32;
                self.proc.process(&mut out, 2, SR);
                self.clock.end_block(BLOCK, SR);
                all.extend(out.chunks(2).map(|f| f[0]));
            }
            self.app.tick(&Input::default());
            all
        }
        fn state(&self) -> u8 {
            self.app.state()
        }
    }

    /// The audio bus carries the raw loop: its level does not follow the Mixer fader, the app's own output does.
    #[test]
    fn the_audio_bus_block_does_not_follow_the_mixer_fader() {
        let mut peaks = vec![];
        for f in [1.0f32, 0.25, 0.0] {
            let mut r = recorded();
            r.app.mixer_gain.0.set(f);
            r.app.mixer_gain.1.set(0.0);
            let (mut tap, mut own) = (0.0f32, 0.0f32);
            for _ in 0..120 {
                let out = r.run(BLOCK as f32 / SR, &|_| 0.0);
                own = own.max(out.iter().fold(0.0f32, |m, v| m.max(v.abs())));
                tap = tap.max(r.app.bus_out.lock().unwrap().iter().fold(0.0f32, |m, v| m.max(v.abs())));
            }
            peaks.push((tap, own));
        }
        assert!(peaks[0].0 > 0.05 && peaks[0].1 > 0.05, "it plays: {peaks:?}");
        assert!((peaks[1].0 - peaks[0].0).abs() < 0.01 * peaks[0].0 && (peaks[2].0 - peaks[0].0).abs() < 0.01 * peaks[0].0, "the bus block at any fader: {peaks:?}");
        assert!(peaks[1].1 < peaks[0].1 * 0.9 && peaks[2].1 < 1e-6, "the app's own output still follows the fader: {peaks:?}");
    }

    fn tone(hz: f32, amp: f32) -> impl Fn(f32) -> f32 {
        move |i| amp * (TAU * hz * i / SR).sin()
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }
    fn crossings(x: &[f32]) -> f32 {
        x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 / (x.len() as f32 / SR)
    }

    /// Records one second of a 440 Hz tone and goes to play.
    fn recorded() -> Rig {
        let mut r = rig();
        r.press(0);
        r.run(0.05, &|_| 0.0);
        assert_eq!(r.state(), S_REC);
        r.run(1.0, &tone(440.0, 0.5));
        r.press(0);
        r.run(0.02, &|_| 0.0);
        assert_eq!(r.state(), S_OVERDUB, "the second press goes to overdub");
        r.press(0);
        r.run(0.02, &|_| 0.0);
        assert_eq!(r.state(), S_PLAY);
        r
    }

    #[test]
    fn one_button_records_overdubs_and_plays_the_loop_back_in_time() {
        let mut r = recorded();
        let secs = r.app.sh.loop_secs.get();
        assert!((secs - 1.07).abs() < 0.03, "loop length {secs}");
        // Silence in: the loop keeps coming round, with the tone's pitch intact.
        let out = r.run(3.0, &|_| 0.0);
        assert!(rms(&out[48_000..]) > 0.25, "loop plays: {}", rms(&out[48_000..]));
        let f = crossings(&out[24_000..72_000]);
        assert!((f - 440.0).abs() < 25.0, "pitch {f}");
        // The next press overdubs again; one more goes back to play.
        r.press(0);
        r.run(0.02, &|_| 0.0);
        assert_eq!(r.state(), S_OVERDUB);
        assert_eq!(r.app.sh.layers.load(Ordering::Relaxed), 3, "base, the first (empty) overdub layer, and the new one");
    }

    #[test]
    fn overdubs_add_up_and_undo_and_redo_take_them_away_and_bring_them_back() {
        let mut r = recorded();
        r.press(0);
        r.run(1.2, &tone(660.0, 0.3));
        r.press(0);
        r.run(0.1, &|_| 0.0);
        assert_eq!(r.state(), S_PLAY);
        let with = r.run(1.5, &|_| 0.0);
        let louder = rms(&with[with.len() - 24_000..]);
        r.press(2);
        let without = r.run(1.5, &|_| 0.0);
        let quieter = rms(&without[without.len() - 24_000..]);
        assert!(louder > quieter * 1.15, "undo removed the 660 Hz layer: {louder} vs {quieter}");
        r.press(3);
        let back = r.run(1.5, &|_| 0.0);
        assert!((rms(&back[back.len() - 24_000..]) - louder).abs() < louder * 0.1, "redo brings it back");
        // Undo all the way down empties the looper; clear does the same at once.
        for _ in 0..6 {
            r.press(2);
            r.run(0.03, &|_| 0.0);
        }
        assert_eq!(r.state(), S_EMPTY);
        let mut r = recorded();
        r.press(7);
        r.run(0.03, &|_| 0.0);
        assert_eq!(r.state(), S_EMPTY);
        assert!(rms(&r.run(0.5, &|_| 0.0)) < 1e-4);
    }

    #[test]
    fn half_speed_plays_an_octave_down_and_reverse_plays_backwards() {
        let mut r = rig();
        r.press(0);
        r.run(0.05, &|_| 0.0);
        // A rising ramp, 1 s long.
        r.run(1.0, &|i| (i % 48_000.0) / 48_000.0 * 0.8 - 0.4);
        r.press(0);
        r.run(0.03, &|_| 0.0);
        r.press(0);
        r.run(0.05, &|_| 0.0);
        assert_eq!(r.state(), S_PLAY);
        let slope = |x: &[f32]| x.windows(2).map(|w| w[1] - w[0]).filter(|d| d.abs() < 0.2).sum::<f32>();
        let fwd = r.run(0.5, &|_| 0.0);
        assert!(slope(&fwd) > 0.0, "forwards climbs");
        r.press(5);
        r.run(0.5, &|_| 0.0);
        let back = r.run(0.5, &|_| 0.0);
        assert!(slope(&back) < 0.0, "reverse falls");
        r.press(5);
        r.run(0.5, &|_| 0.0);
        r.press(4);
        r.run(0.5, &|_| 0.0);
        let half = r.run(1.0, &|_| 0.0);
        let rate = half.windows(2).map(|w| (w[1] - w[0]).abs()).filter(|d| *d < 0.2).sum::<f32>() / half.len() as f32;
        // A ramp of 0.8 in 48000 frames is 1.67e-5 per frame; at half speed it is half that.
        assert!(rate > 0.5e-5 && rate < 1.3e-5, "half speed slope {rate}");
    }

    #[test]
    fn multiply_makes_the_loop_longer_and_the_old_layers_repeat_inside_it() {
        let mut r = recorded();
        let base = r.app.sh.loop_secs.get();
        r.press(6);
        r.run(0.02, &|_| 0.0);
        // Armed: it starts at the next wrap, runs for three cycles, then a second press closes it at the end of the cycle.
        r.run(base + 0.2, &|_| 0.0);
        assert_eq!(r.state(), S_MULT);
        r.run(base * 1.7, &tone(220.0, 0.3));
        r.press(6);
        r.run(base * 1.2, &tone(220.0, 0.3));
        assert_eq!(r.state(), S_PLAY, "closed");
        let len = r.app.sh.loop_secs.get();
        let k = (len / base).round();
        assert!(k >= 2.0 && (len / base - k).abs() < 0.02, "a whole number of cycles: {base} -> {len}");
        let out = r.run(len, &|_| 0.0);
        assert!(rms(&out) > 0.2);
        let cyc = (base * SR) as usize;
        let (a, b) = (rms(&out[..cyc - 2000]), rms(&out[cyc + 2000..2 * cyc - 2000]));
        assert!(a > 0.2 && b > 0.2, "the base loop repeats in every cycle: {a} {b}");
    }

    #[test]
    fn feedback_fades_the_older_layers_on_each_pass_of_an_overdub() {
        let level_after = |fb: i32| {
            let mut r = recorded();
            r.app.t.set(P_FEEDBACK, fb);
            r.press(0);
            r.run(4.5, &|_| 0.0);
            let o = r.run(0.5, &|_| 0.0);
            rms(&o)
        };
        let (keep, fade) = (level_after(100), level_after(50));
        assert!(keep > 0.2, "{keep}");
        assert!(fade < keep * 0.25, "four passes at 50%: {fade} vs {keep}");
    }

    #[test]
    fn with_sync_on_recording_starts_and_ends_on_the_clock_grid() {
        let mut r = rig();
        r.app.t.set(P_SYNC, 2); // Bar
        r.clock.set_bpm(120.0); // a bar is 2 seconds
        r.clock.start();
        r.run(0.5, &|_| 0.0);
        assert!(r.clock.running());
        // Press mid-bar: nothing records until the bar line.
        r.press(0);
        r.run(0.05, &|_| 0.0);
        assert_eq!(r.state(), S_PEND_REC);
        r.run(1.6, &tone(300.0, 0.4));
        assert_eq!(r.state(), S_REC, "bar line passed");
        assert!(r.clock.recording.load(Ordering::Relaxed), "the clock knows");
        // Stop pressed in the middle of the second bar; the loop closes at the end of it.
        r.run(2.9, &tone(300.0, 0.4));
        r.press(0);
        r.run(0.05, &|_| 0.0);
        assert_eq!(r.state(), S_PEND_CLOSE);
        r.run(2.0, &tone(300.0, 0.4));
        assert_eq!(r.state(), S_OVERDUB);
        let secs = r.app.sh.loop_secs.get();
        assert!((secs - 4.0).abs() < 0.02 || (secs - 6.0).abs() < 0.02, "a whole number of bars: {secs}");
        assert!(r.app.sh.loop_beats.get() >= 8.0);
        // Pressing while waiting cancels.
        let mut r = rig();
        r.app.t.set(P_SYNC, 1);
        r.clock.start();
        r.run(0.1, &|_| 0.0);
        r.press(0);
        r.run(0.01, &|_| 0.0);
        assert_eq!(r.state(), S_PEND_REC);
        r.press(0);
        r.run(0.01, &|_| 0.0);
        assert_eq!(r.state(), S_EMPTY);
        // A stopped clock means no waiting at all.
        let mut r = rig();
        r.app.t.set(P_SYNC, 1);
        r.press(0);
        r.run(0.05, &|_| 0.0);
        assert_eq!(r.state(), S_REC);
    }

    #[test]
    fn stop_restarts_the_loop_and_the_jacks_press_the_buttons() {
        let mut r = recorded();
        r.press(1);
        let o = r.run(0.5, &tone(100.0, 0.1));
        assert_eq!(r.state(), S_STOP);
        assert!(rms(&o) < 0.1 * 0.8 && rms(&o) > 0.04, "only the thru: {}", rms(&o));
        r.press(1);
        r.run(0.05, &|_| 0.0);
        assert_eq!(r.state(), S_PLAY);
        let b = r.modbus.index_of("Looper: Button").unwrap();
        let rec = r.modbus.index_of("Looper: Undo").unwrap();
        // The Button gate: a rising edge is a press.
        // (The gate is read by the interface tick at the end of a run; the audio thread acts on it in the next.)
        r.modbus.get(b).unwrap().set(1.0);
        r.run(0.05, &|_| 0.0);
        r.run(0.05, &|_| 0.0);
        assert_eq!(r.state(), S_OVERDUB);
        r.modbus.get(b).unwrap().set(0.0);
        r.run(0.05, &|_| 0.0);
        r.modbus.get(rec).unwrap().set(1.0);
        r.run(0.05, &|_| 0.0);
        r.run(0.05, &|_| 0.0);
        r.modbus.get(rec).unwrap().set(0.0);
        r.run(0.05, &|_| 0.0);
        // The output jacks: Phase moves, Recording is high while overdubbing.
        let rec_out = r.modbus.peek_source(r.app.src[1]);
        assert_eq!(r.state(), S_OVERDUB);
        assert!(rec_out > 0.5, "recording gate {rec_out}");
        let p1 = r.modbus.peek_source(r.app.src[0]);
        r.run(0.3, &|_| 0.0);
        let p2 = r.modbus.peek_source(r.app.src[0]);
        assert!(p1 != p2 && (0.0..=1.0).contains(&p2), "{p1} {p2}");
    }

    #[test]
    fn rows_shapes_hint_screen_menu_and_saved_settings_follow_the_contract() {
        let mut r = rig();
        for menu in [false, true] {
            if menu {
                r.app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
            }
            assert!(crate::contract::hint_problems(&r.app.hint()).is_empty(), "{}", r.app.hint());
            assert_eq!(r.app.slint_rows().len(), r.app.slint_row_shapes().len());
        }
        assert!(matches!(r.app.slint_extra(), SlintExtra::None));
        r.app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(matches!(r.app.slint_extra(), SlintExtra::Rove(_)));
        // A tap on the screen is the button.
        r.app.slint_pointer_pick(40.0, 40.0);
        r.app.slint_pointer_pick(-1.0, -1.0);
        r.run(0.1, &|_| 0.0);
        assert_eq!(r.state(), S_REC);
        r.app.t.set(P_SYNC, 2);
        r.app.t.set(P_FEEDBACK, 70);
        r.app.t.set(P_SPREAD, 15);
        let saved = r.app.instance_params();
        let mut b = rig();
        b.app.restore_params(&saved);
        for i in 0..NP {
            assert_eq!(b.app.t.get(i), r.app.t.get(i), "{}", DEFS[i].label);
        }
        r.run(0.3, &tone(200.0, 0.4));
        let mut fb = FrameBuffer::new();
        r.app.draw(&mut fb);
        // The Input row never offers the looper's own output.
        for _ in 0..8 {
            r.app.edit(0, 1);
            assert_ne!(r.app.sh.source.load(Ordering::Relaxed), r.app.own);
        }
    }

    #[test]
    fn the_audio_path_allocates_nothing_in_any_state() {
        let mut r = rig();
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut buf = vec![0.0f32; BLOCK * 2];
        let feed = vec![0.3f32; BLOCK];
        *r.feed.lock().unwrap() = feed.clone();
        let steps: [u32; 12] = [C_BUTTON, 0, C_BUTTON, 0, C_BUTTON, C_UNDO, C_REDO, C_MULT, 0, C_STOP, C_STOP, C_CLEAR];
        let ((), n) = crate::apps::studio::tests::alloc_guard::count(|| {
            for c in steps {
                r.app.sh.cmd.fetch_or(c, Ordering::AcqRel);
                for _ in 0..400 {
                    r.proc.process(&mut buf, 2, SR);
                }
            }
        });
        assert_eq!(n, 0, "the audio path made {n} allocator calls");
    }
}
