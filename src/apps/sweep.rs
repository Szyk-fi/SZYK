//! SWEEP: sixteen DJ moves for any sound, one pad each, no music theory needed.
//!
//! Pick a source (the audio input or any app), then hold a pad. Let go and the sound comes back. Pressure is
//! depth: how far the move goes is the Depth setting, and a hand over a depth sensor pushes it further.
//!
//! Row 1, filters that sweep over two beats while the pad is held: LOW CUT (the bass goes), HIGH CUT (a muffle
//! closes), BAND (a narrow window slides up), WOOSH (a resonant rise).
//! Row 2, space: ECHO (eighth note), DUB ECHO (dotted eighth, darker each time round), REVERB (a wash that rings
//! on after you let go), FREEZE (the last moment held as a drone).
//! Row 3, rhythm: STUTTER (the last eighth note repeats), FAST (sixteenth), GATE (chopped in sixteenths), ROLL (a
//! repeat that speeds up the longer you hold).
//! Row 4, tape and cuts: BRAKE (a tape stop), REVERSE (the last beat backwards), CRUSH (grit), DROP (silence).
//!
//! The tempo is the shared clock's. Several pads can be held together. The sound is the one chosen source, not the
//! whole mix (the audio bus has no master-mix source). It is a processor: with no pad held it passes the source
//! through unchanged. Audio thread: no locks, no allocation (everything is allocated in `new`).

use super::szyk_kit::{draw_menu, fill, polyline, scene, small, title, trace_push, trace_read, Deck, ParamDef};
use super::voice_kit::{hardware_input, publish, source_shape, step_source, SourceReader};
use crate::app::{App, Input, RowShape, SlintExtra, SzykDial};
use crate::audio::AudioProcessor;
use crate::audio_bus::{source_opt, AudioBus, BUS_FRAMES, NO_SOURCE};
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const NAME: &str = "Sweep";
pub const ID: &str = "sweep";
const HISTORY: usize = 64;

const P_LEVEL: usize = 0;
const P_DEPTH: usize = 1;
const P_INPUT: usize = 2;
const P_RELEASE: usize = 3;
const P_MIX: usize = 4;
fn show_percent(v: f32) -> String {
    format!("{v:.0}%")
}
fn show_ms(v: f32) -> String {
    format!("{v:.0} ms")
}
static DEFS: [ParamDef; 5] = [
    ParamDef { label: "Level", lo: 0.0, hi: 100.0, default: 100.0, step: 5.0, show: show_percent },
    ParamDef { label: "Depth", lo: 0.0, hi: 100.0, default: 70.0, step: 5.0, show: show_percent },
    ParamDef { label: "Input level", lo: 0.0, hi: 200.0, default: 100.0, step: 5.0, show: show_percent },
    ParamDef { label: "Release", lo: 20.0, hi: 2000.0, default: 200.0, step: 20.0, show: show_ms },
    ParamDef { label: "Mix", lo: 0.0, hi: 100.0, default: 100.0, step: 5.0, show: show_percent },
];

const S_ENV: usize = 0; // ..16: how far each move is in
const S_IN: usize = 16; // ..HISTORY+1: the input's level
const S_OUT: usize = S_IN + HISTORY + 1; // ..HISTORY+1: the output
const S_PEAK: usize = S_OUT + HISTORY + 1; // the output's peak
const S_LEN: usize = S_PEAK + 1;

const BG: Rgb565 = Rgb565::new(1, 6, 7);
const TITLE: Rgb565 = Rgb565::new(10, 50, 28);
const DIM: Rgb565 = Rgb565::new(6, 26, 16);

struct Shared {
    held: AtomicU32,
    source: AtomicUsize,
    hand: AtomicF32,
}

pub struct SweepApp {
    host: Deck,
    sh: Arc<Shared>,
    bus: Arc<AudioBus>,
    own: usize,
    clock: Arc<Clock>,
    mixer_gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    depth_cv: Arc<AtomicF32>,
    mix_cv: Arc<AtomicF32>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    taken: bool,
    /// First of the four setting cards on the panel (a window over the rows).
    from: usize,
}

impl SweepApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, clock: Arc<Clock>) -> Self {
        let bus_out = bus.register(NAME);
        let own = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        let mixer_gain = mixer.register(NAME, &modbus);
        Self {
            host: Deck::new(&DEFS, S_LEN),
            sh: Arc::new(Shared { held: AtomicU32::new(0), source: AtomicUsize::new(NO_SOURCE), hand: AtomicF32::new(0.0) }),
            bus,
            own,
            clock,
            mixer_gain,
            depth_cv: modbus.register("Sweep: Depth"),
            mix_cv: modbus.register("Sweep: Mix"),
            bus_out,
            taken: false,
            from: 0,
        }
    }

    fn source_name(&self) -> String {
        let s = self.sh.source.load(Ordering::Relaxed);
        if s == NO_SOURCE { "Audio input".into() } else { self.bus.source_name(s) }
    }

    fn rows(&self) -> Vec<(String, String, bool)> {
        let mut rows = vec![("Input".to_string(), self.source_name(), false)];
        rows.extend(self.host.params.rows());
        rows
    }

    /// The card for row `row` on the panel (row 0 is the input, the rest are the settings).
    fn card(&self, row: usize, lit: bool) -> SzykDial {
        if row == 0 {
            let src = self.sh.source.load(Ordering::Relaxed) != NO_SOURCE;
            SzykDial { label: "INPUT".into(), setting: "Input".into(), value: self.source_name().to_uppercase(), unit: String::new(), norm: if src { 1.0 } else { 0.0 }, lit }
        } else {
            self.host.params.dial(row - 1, lit)
        }
    }

    fn edit(&mut self, row: usize, d: i32) {
        if row == 0 {
            let cur = self.sh.source.load(Ordering::Relaxed);
            self.sh.source.store(step_source(&self.bus, cur, d, &[self.own]), Ordering::Relaxed);
        } else if row <= DEFS.len() {
            self.host.params.nudge(row - 1, d);
        }
    }
}

impl App for SweepApp {
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port == 0).then(|| source_opt(self.sh.source.load(Ordering::Relaxed)))
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 {
            return false;
        }
        self.sh.source.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        true
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.source.load(Ordering::Relaxed) != NO_SOURCE
    }
    fn hint(&self) -> String {
        if self.host.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} R1 BACK".into()
        } else {
            "HOLD PADS FOR MOVES \u{B7} \u{2191}\u{2193} PICK \u{B7} \u{25C0}\u{25B6} CHANGE \u{B7} L1+\u{25C0}\u{25B6} LEVEL \u{B7} SELECT DEFAULT \u{B7} R1 MENU".into()
        }
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }
    fn slint_selected(&self) -> usize {
        self.host.row
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let mut shapes = vec![source_shape(&self.bus, self.sh.source.load(Ordering::Relaxed), &[self.own])];
        shapes.extend(self.host.params.shapes());
        shapes
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        self.edit(index, delta);
    }
    fn reset_setting(&mut self, label: &str) -> bool {
        if label == "Input" { self.reset_row(0) } else { self.host.reset_label(label) }
    }
    // SELECT resets the selected setting here, so a tap on a menu row must not also press it.
    fn row_tap_presses_select(&self) -> bool {
        false
    }
    fn reset_row(&mut self, row: usize) -> bool {
        if row == 0 {
            self.sh.source.store(NO_SOURCE, Ordering::Relaxed);
            true
        } else {
            self.host.reset_row(row - 1)
        }
    }
    fn focus_setting(&mut self, label: &str) -> bool {
        if label == "Input" {
            self.host.row = 0;
            return true;
        }
        match self.host.params.index(label) {
            Some(i) => {
                self.host.row = i + 1;
                true
            }
            None => false,
        }
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        self.host.params.save()
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        self.host.params.restore(saved);
    }

    fn tick(&mut self, input: &Input) {
        if input.shoulder_press[1] {
            self.host.menu = !self.host.menu;
        }
        let rows = DEFS.len() + 1;
        if input.navigation_steps != 0 {
            self.host.row = (self.host.row as i32 + input.navigation_steps).rem_euclid(rows as i32) as usize;
        }
        self.host.row = self.host.row.min(rows - 1);
        // D-pad left / right change the picked row; with L1 held they are the second dial, which is Level.
        let lr = if input.nav_x != 0 { input.nav_x } else { input.knob2 };
        if input.shoulders[0] {
            let d = lr + input.knob1;
            if d != 0 {
                self.edit(P_LEVEL + 1, d);
            }
        } else if lr != 0 {
            self.edit(self.host.row, lr);
        }
        if input.knob1_press || input.knob2_press {
            self.reset_row(self.host.row);
        }
        let mask = if self.host.menu { 0 } else { input.grid.iter().enumerate().fold(0u32, |m, (i, d)| m | ((*d as u32) << i)) };
        self.sh.held.store(mask, Ordering::Relaxed);
        self.sh.hand.set(if self.host.menu { 0.0 } else { input.hands[0].max(input.hands[1]).clamp(0.0, 1.0) });
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let scope = &self.host.scope;
        let env: [f32; 16] = std::array::from_fn(|i| scope[S_ENV + i].get());
        let mut marks = Vec::new();
        for (i, e) in env.iter().enumerate() {
            let (x, y) = (90.0 + (i % 4) as f32 * 113.0, 50.0 + (i / 4) as f32 * 62.0);
            if *e > 0.05 {
                marks.extend([x, y, 34.0, 3.0, x, y, 14.0 + 10.0 * e, 2.0]);
            } else {
                marks.extend([x, y, 16.0, 0.0]);
            }
        }
        let x_of = |i: usize| 20.0 + i as f32 * 480.0 / (HISTORY - 1) as f32;
        let input_trace = trace_read(&scope[S_IN..S_IN + HISTORY + 1]);
        let out_trace = trace_read(&scope[S_OUT..S_OUT + HISTORY + 1]);
        let names: Vec<&str> = (0..16).filter(|i| env[*i] > 0.3).map(|i| engine::NAMES[i]).collect();
        let has_source = self.sh.source.load(Ordering::Relaxed) != NO_SOURCE;
        let room = 4usize;
        let rows = DEFS.len() + 1;
        let sel = self.host.row.min(rows - 1);
        let mut from = self.from.min(rows - room);
        if sel < from {
            from = sel;
        } else if sel >= from + room {
            from = sel + 1 - room;
        }
        self.from = from;
        let cards: Vec<SzykDial> = (from..from + room).map(|i| self.card(i, i == sel)).collect();
        let kicker = if has_source { format!("HOLD A PAD \u{B7} {}", self.source_name().to_uppercase()) } else { "NO INPUT PATCHED: PICK TEST TONE AS THE SOURCE TO HEAR IT".to_string() };
        let status = match names.len() {
            0 => "LIVE".to_string(),
            1 => names[0].to_string(),
            n => format!("{} +{}", names[0], n - 1),
        };
        let lines: String = (1..4).map(|r| format!("M 20 {} L 500 {} ", 19.0 + r as f32 * 62.0, 19.0 + r as f32 * 62.0)).collect();
        SlintExtra::Szyk(scene(
            19,
            "SWEEP",
            &kicker,
            &status,
            !names.is_empty(),
            scope[S_PEAK].get().min(1.0),
            cards,
            [lines, polyline(input_trace.iter().enumerate().map(|(i, v)| (x_of(i), 34.0 - v.clamp(0.0, 1.0) * 22.0))), String::new(), polyline(out_trace.iter().enumerate().map(|(i, v)| (i as f32 * 520.0 / (HISTORY - 1) as f32, 26.0 - v.clamp(-1.0, 1.0) * 22.0)))],
            env,
            marks,
            "SWEEP: OUT",
            "HOLD PADS   D-PAD up/down pick, left/right change   SELECT default   R1 menu",
        ))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let held: Vec<&str> = (0..16).filter(|i| self.host.scope[S_ENV + i].get() > 0.3).map(|i| engine::NAMES[i]).collect();
        small(fb, &format!("{}   {}", self.source_name(), if held.is_empty() { "hold a pad".to_string() } else { held.join(" + ") }), 20, 120, TITLE);
        small(fb, "Pads: filters, echoes, stutters, tape stop.  D-pad picks and changes.  R1: menu", 20, 344, DIM);
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        Some(Box::new(Proc {
            params: Arc::clone(&self.host.params),
            scope: Arc::clone(&self.host.scope),
            sh: Arc::clone(&self.sh),
            clock: Arc::clone(&self.clock),
            reader: SourceReader::new(Arc::clone(&self.bus)),
            hw: hardware_input(&self.bus),
            mono_in: Vec::with_capacity(BUS_FRAMES),
            mono_out: vec![0.0; BUS_FRAMES],
            pre: vec![0.0; BUS_FRAMES],
            gain: (Arc::clone(&self.mixer_gain.0), Arc::clone(&self.mixer_gain.1)),
            depth_cv: Arc::clone(&self.depth_cv),
            mix_cv: Arc::clone(&self.mix_cv),
            bus_out: Arc::clone(&self.bus_out),
            engine: engine::Sweep::new(),
        }))
    }
}

struct Proc {
    params: Arc<super::szyk_kit::Params>,
    scope: Arc<Vec<AtomicF32>>,
    sh: Arc<Shared>,
    clock: Arc<Clock>,
    reader: SourceReader,
    hw: usize,
    mono_in: Vec<f32>,
    mono_out: Vec<f32>,
    pre: Vec<f32>,
    gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    depth_cv: Arc<AtomicF32>,
    mix_cv: Arc<AtomicF32>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    engine: engine::Sweep,
}

impl AudioProcessor for Proc {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        buffer.fill(0.0);
        let channels = channels.max(1);
        let frames = (buffer.len() / channels).min(self.mono_out.len());
        if frames == 0 || !sr.is_finite() || sr < 8000.0 {
            return;
        }
        let p = &self.params;
        let src = self.sh.source.load(Ordering::Relaxed);
        let src = if src == NO_SOURCE { self.hw } else { src };
        let in_gain = p.get(P_INPUT) / 100.0;
        self.mono_in.clear();
        self.mono_in.extend(self.reader.read(src).iter().map(|v| v * in_gain));
        let snap = self.clock.snap();
        let beat = 60.0 / snap.bpm.clamp(40.0, 300.0);
        let d = p.get(P_DEPTH) / 100.0;
        let depth = (d + self.sh.hand.get() * (1.0 - d) + self.depth_cv.get()).clamp(0.0, 1.0);
        let held = self.sh.held.load(Ordering::Relaxed) as u16;
        self.engine.process(&self.mono_in, &mut self.mono_out[..frames], sr, beat, held, depth, p.get(P_RELEASE) / 1000.0);
        // The audio bus carries the result at the app's own Level with the Mixer fader at unity.
        let own_level = (p.get(P_LEVEL) / 100.0).clamp(0.0, 1.5);
        let level = own_level * (self.gain.0.get() + self.gain.1.get()).clamp(0.0, 1.0);
        // Mix: how much of the moves is heard against the source straight through.
        let mix = (p.get(P_MIX) / 100.0 + self.mix_cv.get()).clamp(0.0, 1.0);
        let mut peak = 0.0f32;
        for n in 0..frames {
            let s = self.mono_out[n] * mix + self.mono_in.get(n).copied().unwrap_or(0.0) * (1.0 - mix);
            self.pre[n] = (s * own_level).clamp(-4.0, 4.0);
            let v = (s * level).clamp(-4.0, 4.0);
            peak = peak.max(v.abs());
            let frame = &mut buffer[n * channels..(n + 1) * channels];
            for c in frame.iter_mut() {
                *c = v;
            }
        }
        publish(&self.bus_out, &self.pre[..frames]);
        let scope = &self.scope;
        for i in 0..16 {
            scope[S_ENV + i].set(self.engine.env[i]);
        }
        trace_push(&scope[S_IN..S_IN + HISTORY + 1], self.mono_in.iter().fold(0.0f32, |m, v| m.max(v.abs())).min(1.0));
        trace_push(&scope[S_OUT..S_OUT + HISTORY + 1], self.mono_out[frames - 1].clamp(-1.0, 1.0));
        scope[S_PEAK].set(peak);
    }
}

pub(crate) mod engine {
    use std::f32::consts::{PI, TAU};

    pub const MOVES: usize = 16;
    pub const NAMES: [&str; MOVES] = ["LOW CUT", "HIGH CUT", "BAND", "WOOSH", "ECHO", "DUB ECHO", "REVERB", "FREEZE", "STUTTER", "FAST", "GATE", "ROLL", "BRAKE", "REVERSE", "CRUSH", "DROP"];
    /// About 5.5 s at 48 kHz: the capture the stutters, freeze, reverse and brake read from.
    const CAP: usize = 1 << 18;
    const DLY: usize = 1 << 17;
    /// The moves that replace the sound while held (the others add to it: the echoes and the reverb).
    const REPLACE: [usize; 13] = [0, 1, 2, 3, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    /// Comb and allpass lengths of the reverb, tuned at 48 kHz.
    const COMBS: [usize; 4] = [1557, 1617, 1491, 1422];
    const ALLPASS: [usize; 2] = [225, 556];

    #[derive(Clone, Copy, Default)]
    struct Slice {
        anchor: usize,
        start: usize,
        len: usize,
        u: usize,
    }

    fn svf(state: &mut [f32; 2], x: f32, fc: f32, q: f32, sr: f32) -> (f32, f32) {
        let fc = fc.clamp(20.0, sr * 0.45);
        let g = (PI * fc / sr).tan();
        let k = 1.0 / q.max(0.5);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - state[1];
        let v1 = a1 * state[0] + a2 * v3;
        let v2 = state[1] + a2 * state[0] + a3 * v3;
        state[0] = 2.0 * v1 - state[0];
        state[1] = 2.0 * v2 - state[1];
        (v1 * k, v2)
    }

    pub struct Sweep {
        ring: Vec<f32>,
        w: usize,
        /// How far each move is in, 0..1.
        pub env: [f32; MOVES],
        held_for: [f32; MOVES],
        was: [bool; MOVES],
        slice: [Slice; MOVES],
        hp: [f32; 2],
        lp: [f32; 2],
        bp: [f32; 2],
        wo: [f32; 2],
        delay: [Vec<f32>; 2],
        dw: [usize; 2],
        dtime: [f32; 2],
        dub_lp: f32,
        primed: bool,
        combs: Vec<(Vec<f32>, usize, f32)>,
        allpass: Vec<(Vec<f32>, usize)>,
        brake_lag: f32,
        gate_g: f32,
        crush_held: f32,
        crush_n: u32,
    }

    impl Sweep {
        pub fn new() -> Self {
            Sweep {
                ring: vec![0.0; CAP],
                w: 0,
                env: [0.0; MOVES],
                held_for: [0.0; MOVES],
                was: [false; MOVES],
                slice: [Slice::default(); MOVES],
                hp: [0.0; 2],
                lp: [0.0; 2],
                bp: [0.0; 2],
                wo: [0.0; 2],
                delay: [vec![0.0; DLY], vec![0.0; DLY]],
                dw: [0; 2],
                dtime: [0.0; 2],
                dub_lp: 0.0,
                primed: false,
                combs: COMBS.iter().map(|n| (vec![0.0; *n], 0, 0.0)).collect(),
                allpass: ALLPASS.iter().map(|n| (vec![0.0; *n], 0)).collect(),
                brake_lag: 0.0,
                gate_g: 1.0,
                crush_held: 0.0,
                crush_n: 0,
            }
        }

        fn engage(&mut self, i: usize, beat: f32, sr: f32) {
            self.held_for[i] = 0.0;
            let len = match i {
                7 => 0.06 * sr,
                8 | 11 => beat * 0.5 * sr,
                9 => beat * 0.25 * sr,
                13 => beat * sr,
                _ => 0.0,
            } as usize;
            match i {
                7 | 8 | 9 | 11 | 13 => {
                    let len = len.clamp(64, CAP / 2);
                    self.slice[i] = Slice { anchor: self.w, start: (self.w + CAP - len) % CAP, len, u: 0 };
                }
                0 => self.hp = [0.0; 2],
                1 => self.lp = [0.0; 2],
                2 => self.bp = [0.0; 2],
                3 => self.wo = [0.0; 2],
                12 => self.brake_lag = 0.0,
                _ => {}
            }
        }

        fn slice_read(&mut self, i: usize, rev: bool, fade: usize, beat: f32, sr: f32) -> f32 {
            let s = self.slice[i];
            if s.len == 0 {
                return 0.0;
            }
            let idx = (if rev { s.start + s.len - 1 - s.u } else { s.start + s.u }) % CAP;
            let f = fade.min(s.len / 2).max(1);
            let g = if s.u < f {
                s.u as f32 / f as f32
            } else if s.u + f > s.len {
                (s.len - s.u) as f32 / f as f32
            } else {
                1.0
            };
            let v = self.ring[idx] * g;
            // ROLL: each time round it is shorter, down to a quarter of where it began over two beats of holding.
            let roll_len = ((beat * (0.5 - 0.375 * (self.held_for[11] / (beat * 2.0)).min(1.0))) * sr) as usize;
            let sl = &mut self.slice[i];
            sl.u += 1;
            if sl.u >= sl.len {
                sl.u = 0;
                if i == 11 {
                    let len = roll_len.clamp(64, CAP / 2);
                    sl.len = len;
                    sl.start = (sl.anchor + CAP - len) % CAP;
                }
            }
            v
        }

        /// One block: `input` is the source (shorter than `out` means silence after its end), `held` has a bit
        /// per pad, `depth` is 0..1, `release` and `beat` are in seconds.
        #[allow(clippy::too_many_arguments)]
        pub fn process(&mut self, input: &[f32], out: &mut [f32], sr: f32, beat: f32, held: u16, depth: f32, release: f32) {
            let sr = if sr.is_finite() { sr.max(8000.0) } else { 48_000.0 };
            let depth = if depth.is_finite() { depth.clamp(0.0, 1.0) } else { 0.0 };
            let beat = if beat.is_finite() { beat.clamp(0.2, 2.0) } else { 0.5 };
            let release = if release.is_finite() { release.clamp(0.02, 3.0) } else { 0.2 };
            let dt = 1.0 / sr;
            let att = 1.0 - (-1.0 / (0.006 * sr)).exp();
            let rel = 1.0 - (-1.0 / (release * sr)).exp();
            let c_gate = 1.0 - (-1.0 / (0.0015 * sr)).exp();
            let sweep_secs = (beat * 2.0).clamp(0.6, 4.0);
            for i in 0..MOVES {
                let on = held >> i & 1 == 1;
                if on && !self.was[i] {
                    self.engage(i, beat, sr);
                }
                self.was[i] = on;
            }
            let dtarget = [(beat * 0.5 * sr).clamp(64.0, (DLY - 2) as f32), (beat * 0.75 * sr).clamp(64.0, (DLY - 2) as f32)];
            if !self.primed {
                self.dtime = dtarget;
                self.primed = true;
            }
            for n in 0..out.len() {
                let x = input.get(n).copied().unwrap_or(0.0);
                let x = if x.is_finite() { x.clamp(-4.0, 4.0) } else { 0.0 };
                self.ring[self.w] = x;
                for i in 0..MOVES {
                    let on = held >> i & 1 == 1;
                    self.env[i] += ((on as u8 as f32) - self.env[i]) * if on { att } else { rel };
                    if on {
                        self.held_for[i] += dt;
                    } else if self.env[i] < 0.002 {
                        self.held_for[i] = 0.0;
                    }
                }
                let mut y = [0.0f32; MOVES];
                let prog = |s: &Self, i: usize| (s.held_for[i] / sweep_secs).min(1.0);
                if self.env[0] > 0.001 {
                    let fc = 30.0 * ((300.0 + 6700.0 * depth) / 30.0).powf(prog(self, 0));
                    let a = 1.0 - (-TAU * fc / sr).exp();
                    self.hp[0] += a * (x - self.hp[0]);
                    self.hp[1] += a * (self.hp[0] - self.hp[1]);
                    y[0] = x - self.hp[1];
                }
                if self.env[1] > 0.001 {
                    let fc = 18_000.0 * ((2000.0 - 1850.0 * depth) / 18_000.0).powf(prog(self, 1));
                    let a = 1.0 - (-TAU * fc / sr).exp();
                    self.lp[0] += a * (x - self.lp[0]);
                    self.lp[1] += a * (self.lp[0] - self.lp[1]);
                    y[1] = self.lp[1];
                }
                if self.env[2] > 0.001 {
                    let p = prog(self, 2);
                    y[2] = svf(&mut self.bp, x, 250.0 * 16.0f32.powf(p), 2.0 + 8.0 * depth, sr).0 * 2.0;
                }
                if self.env[3] > 0.001 {
                    let p = prog(self, 3);
                    y[3] = (svf(&mut self.wo, x, 100.0 * 80.0f32.powf(p), 2.0 + 10.0 * depth, sr).1 * 0.8).clamp(-2.0, 2.0);
                }
                // The echoes: the line is fed only while the pad is held, and rings on after.
                for j in 0..2 {
                    self.dtime[j] += (dtarget[j] - self.dtime[j]) * 0.0005;
                    let rp = (self.dw[j] as f32 - self.dtime[j]).rem_euclid(DLY as f32);
                    let (i0, fr) = (rp as usize % DLY, rp - rp.floor());
                    let mut d = self.delay[j][i0] * (1.0 - fr) + self.delay[j][(i0 + 1) % DLY] * fr;
                    let fb = if j == 0 { 0.30 + 0.45 * depth } else { 0.40 + 0.40 * depth };
                    if j == 1 {
                        self.dub_lp += 0.35 * (d - self.dub_lp);
                        d = self.dub_lp;
                    }
                    self.delay[j][self.dw[j]] = (x * self.env[4 + j] + d * fb).clamp(-4.0, 4.0);
                    self.dw[j] = (self.dw[j] + 1) % DLY;
                    y[4 + j] = d;
                }
                // The reverb: four combs into two allpasses, fed only while held.
                let rin = x * self.env[6] * 0.25;
                let fbk = 0.80 + 0.10 * depth;
                let mut acc = 0.0;
                for (buf, i, lp) in self.combs.iter_mut() {
                    let o = buf[*i];
                    *lp = o * 0.7 + *lp * 0.3;
                    buf[*i] = (rin + *lp * fbk).clamp(-4.0, 4.0);
                    *i = (*i + 1) % buf.len();
                    acc += o;
                }
                for (buf, i) in self.allpass.iter_mut() {
                    let b = buf[*i];
                    buf[*i] = acc + b * 0.5;
                    acc = -acc + b;
                    *i = (*i + 1) % buf.len();
                }
                y[6] = acc * (0.5 + 0.5 * depth);
                let fade = (0.002 * sr) as usize;
                if self.env[7] > 0.001 {
                    y[7] = self.slice_read(7, false, (0.012 * sr) as usize, beat, sr);
                }
                for i in [8, 9, 11] {
                    if self.env[i] > 0.001 {
                        y[i] = self.slice_read(i, false, fade, beat, sr);
                    }
                }
                if self.env[13] > 0.001 {
                    y[13] = self.slice_read(13, true, fade, beat, sr);
                }
                if self.env[10] > 0.001 {
                    let period = beat * 0.25;
                    let open = (self.held_for[10] % period) / period < 0.7 - 0.4 * depth;
                    self.gate_g += ((open as u8 as f32) - self.gate_g) * c_gate;
                    y[10] = x * self.gate_g;
                }
                if self.env[12] > 0.001 {
                    let bt = 0.35 + (1.0 - depth) * 0.8;
                    let p = (self.held_for[12] / bt).min(1.0);
                    self.brake_lag = (self.brake_lag + 1.0 - (1.0 - p) * (1.0 - p)).min((CAP - 4) as f32);
                    let rp = (self.w as f32 - self.brake_lag).rem_euclid(CAP as f32);
                    let (i0, fr) = (rp as usize % CAP, rp - rp.floor());
                    y[12] = if p >= 1.0 { 0.0 } else { (self.ring[i0] * (1.0 - fr) + self.ring[(i0 + 1) % CAP] * fr) * (1.0 - p).sqrt() };
                }
                if self.env[14] > 0.001 {
                    if self.crush_n == 0 {
                        let levels = (11.0 - depth * 8.0).exp2();
                        self.crush_held = (x * levels).round() / levels;
                        self.crush_n = 1 + (depth * 15.0) as u32;
                    }
                    self.crush_n -= 1;
                    y[14] = self.crush_held;
                }
                let (mut total, mut wet) = (0.0, 0.0);
                for i in REPLACE {
                    total += self.env[i];
                    wet += self.env[i] * y[i];
                }
                let o = x * (1.0f32 - total).max(0.0) + wet / total.max(1.0) + y[4] * 0.7 + y[5] * 0.7 + y[6];
                out[n] = if o.is_finite() { o.clamp(-4.0, 4.0) } else { 0.0 };
                self.w = (self.w + 1) % CAP;
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(SweepApp::new(ctx.get(), ctx.get(), ctx.get(), Clock::shared()))
}

#[cfg(test)]
mod tests {
    use super::engine::Sweep;
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;
    const BLOCK: usize = 480;
    const BEAT: f32 = 0.5;

    /// Runs `secs` of `f(n)` through the engine with `held` pads down; returns what came out.
    fn run(e: &mut Sweep, start: usize, secs: f32, held: u16, f: &dyn Fn(usize) -> f32) -> Vec<f32> {
        let total = (secs * SR) as usize;
        let mut all = Vec::with_capacity(total);
        let mut out = vec![0.0f32; BLOCK];
        for b in 0..total / BLOCK {
            let input: Vec<f32> = (0..BLOCK).map(|i| f(start + b * BLOCK + i)).collect();
            e.process(&input, &mut out, SR, BEAT, held, 0.7, 0.2);
            all.extend_from_slice(&out);
        }
        all
    }
    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
    }
    fn tone(hz: f32, amp: f32) -> impl Fn(usize) -> f32 {
        move |n| amp * (TAU * hz * n as f32 / SR).sin()
    }
    fn noise(n: usize) -> f32 {
        let mut x = (n as u32).wrapping_mul(2654435761).wrapping_add(12345);
        x ^= x >> 15;
        x = x.wrapping_mul(2246822519);
        x ^= x >> 13;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    #[test]
    fn with_no_pad_held_the_source_passes_through_unchanged() {
        let mut e = Sweep::new();
        let f = tone(220.0, 0.5);
        let out = run(&mut e, 0, 1.0, 0, &f);
        assert!(out.iter().enumerate().all(|(n, v)| *v == f(n)));
    }

    #[test]
    fn low_cut_removes_the_bass_and_high_cut_the_treble() {
        let mut e = Sweep::new();
        let out = run(&mut e, 0, 4.0, 1 << 0, &tone(100.0, 0.5));
        assert!(rms(&out[out.len() - 24_000..]) < 0.02, "LOW CUT on a 100 Hz tone: {}", rms(&out[out.len() - 24_000..]));
        let mut e = Sweep::new();
        let out = run(&mut e, 0, 4.0, 1 << 1, &tone(8000.0, 0.5));
        assert!(rms(&out[out.len() - 24_000..]) < 0.02, "HIGH CUT on an 8 kHz tone");
        // And at the start of the sweep it has hardly begun.
        let mut e = Sweep::new();
        let out = run(&mut e, 0, 0.1, 1 << 1, &tone(1000.0, 0.5));
        assert!(rms(&out[2400..]) > 0.25);
    }

    #[test]
    fn stutter_repeats_the_last_eighth_note_and_ignores_what_comes_after() {
        let mut e = Sweep::new();
        run(&mut e, 0, 1.0, 0, &noise);
        let out = run(&mut e, 48_000, 1.0, 1 << 8, &noise);
        let len = (BEAT * 0.5 * SR) as usize;
        assert_eq!(len, 12_000);
        for n in 6000..6000 + len {
            assert!((out[n] - out[n + len]).abs() < 1e-4, "repeats at {n}");
        }
        assert!(rms(&out[6000..18_000]) > 0.1);
    }

    #[test]
    fn reverse_plays_the_last_beat_backwards() {
        let mut e = Sweep::new();
        let ramp = |n: usize| n as f32 / 96_000.0;
        run(&mut e, 0, 1.0, 0, &ramp);
        let out = run(&mut e, 48_000, 0.4, 1 << 13, &ramp);
        for n in 9600..9700 {
            assert!(out[n + 1] < out[n], "falling at {n}: {} {}", out[n], out[n + 1]);
        }
    }

    #[test]
    fn echo_repeats_an_impulse_on_the_eighth_note() {
        let mut e = Sweep::new();
        let out = run(&mut e, 0, 2.0, 1 << 4, &|n| if n == 48_000 { 1.0 } else { 0.0 });
        let d = (BEAT * 0.5 * SR) as usize;
        assert!((out[48_000 + d] - 0.7).abs() < 0.02, "first repeat {}", out[48_000 + d]);
        assert!((out[48_000 + 2 * d] - 0.7 * 0.615).abs() < 0.02, "second repeat {}", out[48_000 + 2 * d]);
    }

    #[test]
    fn reverb_rings_on_after_the_pad_is_let_go() {
        let mut e = Sweep::new();
        run(&mut e, 0, 0.3, 1 << 6, &tone(300.0, 0.5));
        let tail = run(&mut e, 14_400, 0.5, 0, &|_| 0.0);
        assert!(rms(&tail[4800..9600]) > 0.005, "a tail: {}", rms(&tail[4800..9600]));
        assert!(rms(&tail[tail.len() - 2400..]) < rms(&tail[4800..9600]), "and it dies away");
    }

    #[test]
    fn brake_slows_to_a_stop_and_drop_is_silence() {
        let mut e = Sweep::new();
        let out = run(&mut e, 0, 1.5, 1 << 12, &tone(220.0, 0.5));
        let crossings = |s: &[f32]| s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!(crossings(&out[24_000..28_800]) < crossings(&out[4800..9600]), "slower later");
        assert!(rms(&out[out.len() - 4800..]) < 0.01, "stopped");
        let mut e = Sweep::new();
        let out = run(&mut e, 0, 0.5, 1 << 15, &tone(220.0, 0.5));
        assert!(rms(&out[out.len() - 4800..]) < 1e-4);
    }

    #[test]
    fn gate_chops_in_sixteenths_and_crush_loses_resolution() {
        let mut e = Sweep::new();
        let out = run(&mut e, 0, 2.0, 1 << 10, &|_| 0.8);
        let closed = out[19_200..].iter().filter(|v| v.abs() < 0.05).count() as f32 / out[19_200..].len() as f32;
        assert!((0.4..0.75).contains(&closed), "closed {closed}");
        let rises = out[19_200..].windows(2).filter(|w| w[0] < 0.4 && w[1] >= 0.4).count();
        assert!((10..=16).contains(&rises), "{rises} chops");
        let mut e = Sweep::new();
        let out = run(&mut e, 0, 0.5, 1 << 14, &tone(220.0, 0.5));
        let mut seen: Vec<i32> = out[9600..].iter().map(|v| (v * 1.0e5) as i32).collect();
        seen.sort_unstable();
        seen.dedup();
        assert!(seen.len() < 120, "{} levels", seen.len());
    }

    #[test]
    fn every_move_changes_the_sound_and_all_of_them_together_stay_sane() {
        for i in 0..16 {
            let mut e = Sweep::new();
            let f = |n: usize| tone(220.0, 0.4)(n) + 0.1 * noise(n);
            let out = run(&mut e, 0, 2.0, 1 << i, &f);
            assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 4.0), "{} finite", super::engine::NAMES[i]);
            let diff = out[out.len() - 24_000..].iter().enumerate().map(|(k, v)| (v - f(out.len() - 24_000 + k)).abs()).fold(0.0f32, f32::max);
            assert!(diff > 0.01, "{} changes the sound ({diff})", super::engine::NAMES[i]);
        }
        let mut e = Sweep::new();
        let out = run(&mut e, 0, 4.0, 0xFFFF, &noise);
        assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 4.0));
        // Odd settings and odd input never produce anything odd.
        let mut buf = vec![0.0f32; 256];
        for bad in [f32::NAN, f32::INFINITY, -1.0, 1.0e30] {
            e.process(&[bad; 256], &mut buf, bad, bad, 0xFFFF, bad, bad);
            assert!(buf.iter().all(|v| v.is_finite() && v.abs() <= 4.0));
        }
    }

    struct Rig {
        app: SweepApp,
        feed: Arc<Mutex<Vec<f32>>>,
        proc: Box<dyn AudioProcessor>,
        t: usize,
    }
    fn rig() -> Rig {
        let modbus = Arc::new(ModBus::new());
        let bus = Arc::new(AudioBus::new());
        let feed = bus.register("Test Input");
        let mut app = SweepApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::clone(&bus), Arc::new(Clock::new()));
        assert!(app.set_audio_input(0, bus.index_of("Test Input")));
        let proc = app.audio_processor().unwrap();
        Rig { app, feed, proc, t: 0 }
    }
    impl Rig {
        fn run(&mut self, secs: f32, pads: &[usize]) -> Vec<f32> {
            let mut input = Input::default();
            for p in pads {
                input.grid[*p] = true;
            }
            self.app.tick(&input);
            let mut all = vec![];
            let mut out = vec![0.0f32; BLOCK * 2];
            for _ in 0..(secs * SR) as usize / BLOCK {
                *self.feed.lock().unwrap() = (0..BLOCK).map(|i| tone(220.0, 0.5)(self.t + i)).collect();
                self.t += BLOCK;
                self.proc.process(&mut out, 2, SR);
                all.extend(out.chunks(2).map(|f| f[0]));
            }
            all
        }
    }

    #[test]
    fn the_app_drops_a_source_on_a_pad_and_gives_it_back() {
        let mut r = rig();
        let out = r.run(0.3, &[]);
        assert!(rms(&out[4800..]) > 0.3, "the source plays through");
        let out = r.run(0.3, &[15]);
        assert!(rms(&out[4800..]) < 0.01, "DROP");
        let SlintExtra::Szyk(s) = r.app.slint_extra() else { panic!("the panel") };
        assert_eq!((s.kind, s.dials.len(), s.status.as_str()), (19, 4, "DROP"));
        assert!(s.kicker.contains("TEST INPUT"), "{}", s.kicker);
        let out = r.run(0.5, &[]);
        assert!(rms(&out[out.len() - 4800..]) > 0.3, "and it comes back");
        assert!(r.bus_out_peak() > 0.3);
        let rows = r.app.slint_rows();
        assert_eq!((rows[0].0.as_str(), rows[0].1.as_str(), rows.len()), ("Input", "Test Input", 6));
    }

    impl Rig {
        fn bus_out_peak(&self) -> f32 {
            self.app.bus_out.lock().unwrap().iter().fold(0.0f32, |m, v| m.max(v.abs()))
        }
    }
}
