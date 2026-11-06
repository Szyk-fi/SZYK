//! Vocoder: a channel vocoder. The modulator (the audio input, any app's output, or a built-in talking voice) is split
//! into bands; an envelope follower on each band sets the level of the same band of the carrier (a built-in synth you
//! play with pads, MIDI and the note bus, or any app's output), so the carrier speaks.
//!
//! * Bands: 6, 8, 12, 16, 20, 24 or 32, log-spaced; each band is a fourth-order band-pass (two TPT state-variable
//!   band-passes in series), on the modulator side and again on the carrier side.
//! * Classic: 140 Hz to 5.5 kHz, rectifier plus one-pole follower (3 ms attack, the Release row), carrier as it comes:
//!   the buzzy, band-limited sound of the hardware vocoders of the 1970s.
//!   Modern: 80 Hz to 12 kHz, 1.5 ms attack, lower bands release more slowly (speech energy moves slower there), the
//!   modulator is pre-emphasised (x[n] - 0.6 x[n-1]) for consonant clarity, and each carrier band is divided by its own
//!   peak follower so that any carrier (a dull pad, a bright saw) speaks equally: carrier whitening.
//! * Formant: shifts the carrier bands up or down by up to an octave while the modulator bands stay put, which moves
//!   the vowels (chipmunk or giant) without moving the pitch of the carrier. A CV adds up to +-12 semitones.
//! * Hold: freezes the envelopes (the Hold row, a tap on the screen, or the Hold gate): the last vowel drones on.
//! * Sibilance: the modulator above 6 kHz drives high-passed noise that is added after the bands: the carrier has no
//!   energy for "s" and "t" otherwise. Breath adds noise to the built-in synth for the same reason.
//! * Width alternates the bands left and right; Mix is wet against the modulator itself.
//! * The built-in voice is a talking robot: a buzz through the formants of A E I O U with noise bursts, there so that
//!   the vocoder speaks as soon as a note is held. It is a source like any other: pick the real input in the Modulator
//!   row.
//!
//! Audio thread: arrays of fixed size, scratch taken from the struct and put back, `try_lock` for the buses.

use crate::app::{App, DawCell, DawExtra, Input, Paint, RowShape, SlintExtra};
use crate::apps::kids_kit::{self as kit, Size2};
use crate::apps::voice_kit::{coef_for, publish, slew, step_source, vowel_formants, Coef, Def, Formants, Hiss, SourceReader, Table, Tpt};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, BUS_FRAMES, NO_SOURCE};
use crate::display::{FrameBuffer, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::{GateJack, ModBus};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const NAME: &str = "Vocoder";
pub const ID: &str = "vocoder";
const MAXB: usize = 32;
const BAND_COUNTS: [usize; 7] = [6, 8, 12, 16, 20, 24, 32];
const VOICES: usize = 8;

const P_MODE: usize = 0;
const P_BANDS: usize = 1;
const P_FORMANT: usize = 2;
const P_RELEASE: usize = 3;
const P_SIB: usize = 4;
const P_HOLD: usize = 5;
const P_WAVE: usize = 6;
const P_BREATH: usize = 7;
const P_OCTAVE: usize = 8;
const P_WIDTH: usize = 9;
const P_MIX: usize = 10;
const NP: usize = 11;

static DEFS: [Def; NP] = [
    Def { label: "Mode", min: 0, max: 1, default: 1, step: 1, wrap: true },
    Def { label: "Bands", min: 0, max: 6, default: 3, step: 1, wrap: false },
    Def { label: "Formant", min: -12, max: 12, default: 0, step: 1, wrap: false },
    Def { label: "Release", min: 1, max: 40, default: 8, step: 1, wrap: false },
    Def { label: "Sibilance", min: 0, max: 100, default: 50, step: 5, wrap: false },
    Def { label: "Hold", min: 0, max: 1, default: 0, step: 1, wrap: true },
    Def { label: "Carrier wave", min: 0, max: 2, default: 2, step: 1, wrap: true },
    Def { label: "Breath", min: 0, max: 100, default: 10, step: 5, wrap: false },
    Def { label: "Octave", min: -2, max: 2, default: 0, step: 1, wrap: false },
    Def { label: "Width", min: 0, max: 100, default: 40, step: 5, wrap: false },
    Def { label: "Mix", min: 0, max: 100, default: 100, step: 5, wrap: false },
];

const MODES: [&str; 2] = ["Classic", "Modern"];
const WAVES: [&str; 3] = ["Saw", "Pulse", "Super saw"];

struct Shared {
    keys: [AtomicU8; 128],
    modulator: AtomicUsize,
    carrier: AtomicUsize,
    /// The modulator's band levels, for the screen.
    bands: [AtomicF32; MAXB],
    in_level: AtomicF32,
    out_level: AtomicF32,
}

pub struct VocoderApp {
    t: Arc<Table<NP>>,
    sh: Arc<Shared>,
    bus: Arc<AudioBus>,
    own: usize,
    mixer_gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    formant_cv: Arc<AtomicF32>,
    mix_cv: Arc<AtomicF32>,
    pitch_cv: Arc<AtomicF32>,
    hold_gate: GateJack,
    bus_out: Arc<Mutex<Vec<f32>>>,
    menu: bool,
    row: usize,
    taken: bool,
    down: bool,
}

impl VocoderApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        let bus_out = bus.register(NAME);
        let own = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        let mixer_gain = mixer.register(NAME, &modbus);
        VocoderApp {
            t: Arc::new(Table::new(&DEFS)),
            sh: Arc::new(Shared {
                keys: std::array::from_fn(|_| AtomicU8::new(0)),
                modulator: AtomicUsize::new(NO_SOURCE),
                carrier: AtomicUsize::new(NO_SOURCE),
                bands: std::array::from_fn(|_| AtomicF32::new(0.0)),
                in_level: AtomicF32::new(0.0),
                out_level: AtomicF32::new(0.0),
            }),
            bus,
            own,
            mixer_gain,
            formant_cv: modbus.register("Vocoder: Formant"),
            mix_cv: modbus.register("Vocoder: Mix"),
            pitch_cv: modbus.register("Vocoder: Carrier Pitch"),
            hold_gate: GateJack::register(&modbus, "Vocoder: Hold"),
            bus_out,
            menu: false,
            row: 0,
            taken: false,
            down: false,
        }
    }

    fn bands(&self) -> usize {
        BAND_COUNTS[self.t.get(P_BANDS) as usize % BAND_COUNTS.len()]
    }

    fn source_name(&self, carrier: bool) -> String {
        let s = if carrier { &self.sh.carrier } else { &self.sh.modulator }.load(Ordering::Relaxed);
        if s == NO_SOURCE { (if carrier { "Built-in synth" } else { "Built-in voice" }).into() } else { self.bus.source_name(s) }
    }

    fn show(&self, i: usize) -> String {
        let v = self.t.get(i);
        match i {
            P_MODE => MODES[v as usize % 2].into(),
            P_BANDS => BAND_COUNTS[v as usize % 7].to_string(),
            P_FORMANT => format!("{v:+} st"),
            P_RELEASE => format!("{} ms", v * 5),
            P_SIB | P_BREATH | P_WIDTH | P_MIX => format!("{v}%"),
            P_HOLD => (if v == 1 { "On" } else { "Off" }).into(),
            P_WAVE => WAVES[v as usize % 3].into(),
            _ => format!("{v:+} oct"),
        }
    }

    fn edit(&mut self, row: usize, d: i32) {
        match row {
            0 | 1 => {
                let a = if row == 1 { &self.sh.carrier } else { &self.sh.modulator };
                a.store(step_source(&self.bus, a.load(Ordering::Relaxed), d, &[self.own]), Ordering::Relaxed);
            }
            r if r <= NP + 1 => self.t.nudge(r - 2, d),
            _ => {}
        }
    }

    /// The same screen as `screen`, as cells of a 784 x 360 panel, so the shell can draw it in the app's own
    /// flavour. Roles ride in `align` of a rect cell: 10 a band column (its fill opacity is the level), 11 a
    /// carrier band marker, 12 a meter track, 13 the input meter fill, 14 the output meter fill.
    fn frame(&self) -> DawExtra {
        const W: f32 = 784.0;
        const H: f32 = 360.0;
        let ink = Paint { k: 1, rgb: 0, a: 1.0 };
        let dim = Paint { k: 1, rgb: 0, a: 0.62 };
        let accent = Paint { k: 2, rgb: 0, a: 1.0 };
        let mut cells: Vec<DawCell> = Vec::new();
        fn text(cells: &mut Vec<DawCell>, x: f32, y: f32, w: f32, t: String, size: f32, c: Paint, align: u8) {
            cells.push(DawCell { x, y, w, h: size + 8.0, fill: Paint::default(), line: Paint::default(), text: t, ink: c, size, align, radius: 0.0 });
        }
        fn rect(cells: &mut Vec<DawCell>, x: f32, y: f32, w: f32, h: f32, fill: Paint, role: u8) {
            cells.push(DawCell { x, y, w, h, fill, line: Paint::default(), text: String::new(), ink: Paint::default(), size: 0.0, align: role, radius: 2.0 });
        }
        let nb = self.bands();
        text(&mut cells, 16.0, 8.0, 200.0, "VOCODER".into(), 20.0, ink, 0);
        text(&mut cells, 300.0, 12.0, 468.0, format!("{}  /  {nb} bands  /  formant {:+}{}", MODES[self.t.get(P_MODE) as usize % 2], self.t.get(P_FORMANT), if self.t.get(P_HOLD) == 1 { "  /  HOLD" } else { "" }), 13.0, dim, 2);
        text(&mut cells, 16.0, 44.0, 380.0, format!("MODULATOR  {}", self.source_name(false)), 13.0, ink, 0);
        text(&mut cells, 16.0, 66.0, 380.0, format!("CARRIER  {}", self.source_name(true)), 13.0, accent, 0);
        let held: Vec<String> = (0..128).filter(|n| self.sh.keys[*n].load(Ordering::Relaxed) > 0).take(6).map(|n| crate::util::note_name(n as i32)).collect();
        text(&mut cells, 400.0, 54.0, 368.0, if held.is_empty() { "play pads or MIDI keys".to_string() } else { held.join(" ") }, 13.0, ink, 2);
        let (x0, x1, base, top) = (40.0f32, 744.0f32, 280.0f32, 110.0f32);
        let w = (x1 - x0) / nb as f32;
        let mode = self.t.get(P_MODE);
        let range_oct = if mode == 0 { (5500.0f32 / 140.0).log2() } else { (12000.0f32 / 80.0).log2() };
        let shift_bands = self.t.get(P_FORMANT) as f32 / 12.0 / (range_oct / nb as f32);
        for k in 0..nb {
            let v = (self.sh.bands[k].get() * 3.0).clamp(0.0, 1.0);
            let x = x0 + k as f32 * w;
            rect(&mut cells, x + 1.0, top, (w - 3.0).max(2.0), base - top, Paint { k: 2, rgb: 0, a: v.max(0.001) }, 10);
            let xs = x0 + (k as f32 + shift_bands) * w;
            if xs >= x0 && xs + w <= x1 + 1.0 {
                rect(&mut cells, xs + 1.0, top - 12.0, (w - 3.0).max(2.0), 5.0, accent, 11);
            }
        }
        for (k, (label, v)) in [("IN", self.sh.in_level.get()), ("OUT", self.sh.out_level.get())].into_iter().enumerate() {
            let y = 298.0 + k as f32 * 24.0;
            text(&mut cells, 16.0, y - 6.0, 60.0, label.into(), 12.0, dim, 0);
            rect(&mut cells, 80.0, y, 664.0, 10.0, Paint::default(), 12);
            rect(&mut cells, 80.0, y, (664.0 * v.clamp(0.0, 1.0)).max(6.0), 10.0, Paint { k: 2, rgb: 0, a: 1.0 }, 13 + k as u8);
        }
        DawExtra { cells, w: W, h: H }
    }

    fn screen(&self, fb: &mut FrameBuffer) {
        let (bg, panel, dim) = (kit::rgb(12, 8, 18), kit::rgb(36, 26, 52), kit::rgb(138, 122, 160));
        let (ink, hot) = (kit::rgb(120, 255, 190), kit::rgb(255, 170, 70));
        kit::clear(fb, bg);
        kit::text(fb, "VOCODER", 12, 7, Size2::Medium, kit::WHITE, -1);
        let nb = self.bands();
        kit::text(fb, &format!("{}  /  {nb} bands  /  formant {:+}{}", MODES[self.t.get(P_MODE) as usize % 2], self.t.get(P_FORMANT), if self.t.get(P_HOLD) == 1 { "  /  HOLD" } else { "" }), WIDTH as i32 - 12, 10, Size2::Small, dim, 1);
        kit::text(fb, &format!("MODULATOR  {}", self.source_name(false)), 12, 34, Size2::Small, ink, -1);
        kit::text(fb, &format!("CARRIER  {}", self.source_name(true)), 12, 50, Size2::Small, hot, -1);
        let held: Vec<String> = (0..128).filter(|n| self.sh.keys[*n].load(Ordering::Relaxed) > 0).take(6).map(|n| crate::util::note_name(n as i32)).collect();
        kit::text(fb, &if held.is_empty() { "play pads or MIDI keys".to_string() } else { held.join(" ") }, WIDTH as i32 - 12, 42, Size2::Small, kit::WHITE, 1);
        // The bands: the modulator's levels as bars, the carrier bands where the formant shift puts them.
        let (x0, x1, base, top) = (40, 600, 280, 90);
        let w = (x1 - x0) as f32 / nb as f32;
        kit::rect(fb, x0 - 4, base + 1, x1 - x0 + 8, 2, panel);
        let mode = self.t.get(P_MODE);
        let range_oct = if mode == 0 { (5500.0f32 / 140.0).log2() } else { (12000.0f32 / 80.0).log2() };
        let shift_bands = self.t.get(P_FORMANT) as f32 / 12.0 / (range_oct / nb as f32);
        for k in 0..nb {
            let v = (self.sh.bands[k].get() * 3.0).clamp(0.0, 1.0);
            let h = (v * (base - top) as f32) as i32;
            let x = x0 + (k as f32 * w) as i32;
            kit::round_rect(fb, x + 1, base - h.max(3), (w as i32 - 3).max(2), h.max(3), 2, kit::blend(panel, ink, 0.25 + 0.75 * v));
            let xs = x0 as f32 + (k as f32 + shift_bands) * w;
            if xs >= x0 as f32 && xs + w <= x1 as f32 + 1.0 {
                kit::rect(fb, xs as i32 + 1, base - h.max(3) - 4, (w as i32 - 3).max(2), 3, hot);
            }
        }
        for (k, (label, v, c)) in [("IN", self.sh.in_level.get(), ink), ("OUT", self.sh.out_level.get(), hot)].into_iter().enumerate() {
            let y = 298 + k as i32 * 16;
            kit::text(fb, label, 40, y, Size2::Small, dim, -1);
            kit::round_rect(fb, 80, y + 1, 500, 9, 3, panel);
            kit::round_rect(fb, 80, y + 1, ((500.0 * v.clamp(0.0, 1.0)) as i32).max(6), 9, 3, c);
        }
        kit::footer(fb, "TAP: HOLD  -  PADS AND MIDI PLAY THE CARRIER  -  LEFT/RIGHT FORMANT  -  R1 MENU", panel, dim);
    }
}

impl App for VocoderApp {
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        !self.menu
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.modulator.load(Ordering::Relaxed) != NO_SOURCE || self.sh.carrier.load(Ordering::Relaxed) != NO_SOURCE || self.sh.keys.iter().any(|k| k.load(Ordering::Relaxed) > 0)
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        match port {
            0 => self.sh.modulator.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed),
            1 => self.sh.carrier.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed),
            _ => return false,
        }
        true
    }
    fn hint(&self) -> String {
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} R1 VOCODER VIEW".into()
        } else {
            "PADS PLAY \u{B7} \u{25C0}\u{25B6} FORMANT \u{B7} \u{2191}\u{2193} BANDS \u{B7} TAP HOLD \u{B7} R1 MENU".into()
        }
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut rows = vec![("Modulator".to_string(), self.source_name(false), false), ("Carrier".to_string(), self.source_name(true), false)];
        rows.extend((0..NP).map(|i| (DEFS[i].label.to_string(), self.show(i), false)));
        rows
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let t = &self.t;
        let kit = crate::apps::voice_kit::source_shape;
        let mut shapes = vec![kit(&self.bus, self.sh.modulator.load(Ordering::Relaxed), &[self.own]), kit(&self.bus, self.sh.carrier.load(Ordering::Relaxed), &[self.own])];
        shapes.extend((0..NP).map(|i| match i {
            P_MODE | P_BANDS | P_HOLD | P_WAVE => t.choice(i),
            _ => t.slider(i),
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
        SlintExtra::Daw(self.frame())
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.down = false;
            return;
        }
        if !self.down && !self.menu {
            self.t.nudge(P_HOLD, 1);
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
        // The carrier synth's keys: MIDI and note-bus keys, and the pads from C3 up.
        for n in 0..128 {
            let pad = (0..16).any(|p| input.grid[p] && 48 + ((3 - p / 4) * 4 + p % 4) == n);
            let v = input.midi_keys.0[n].max(if pad { 100 } else { 0 });
            if self.sh.keys[n].load(Ordering::Relaxed) != v {
                self.sh.keys[n].store(v, Ordering::Relaxed);
            }
        }
        if self.menu {
            if input.navigation_steps != 0 {
                self.row = (self.row as i32 + input.navigation_steps.signum()).clamp(0, NP as i32 + 1) as usize;
            }
            if input.knob2 != 0 {
                self.edit(self.row, input.knob2.signum());
            }
            if input.knob2_press && self.row >= 2 {
                self.t.reset(self.row - 2);
            }
        } else {
            if input.knob2 != 0 {
                self.t.nudge(P_FORMANT, input.knob2.signum());
            }
            if input.navigation_steps != 0 {
                self.t.nudge(P_BANDS, input.navigation_steps.signum());
            }
            if input.knob1 != 0 {
                self.t.nudge(P_SIB, input.knob1.signum());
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
            mod_reader: SourceReader::new(Arc::clone(&self.bus)),
            car_reader: SourceReader::new(Arc::clone(&self.bus)),
            mod_buf: Vec::with_capacity(BUS_FRAMES),
            car_buf: Vec::with_capacity(BUS_FRAMES),
            gain: (Arc::clone(&self.mixer_gain.0), Arc::clone(&self.mixer_gain.1)),
            formant_cv: Arc::clone(&self.formant_cv),
            mix_cv: Arc::clone(&self.mix_cv),
            pitch_cv: Arc::clone(&self.pitch_cv),
            hold_gate: self.hold_gate.clone(),
            bus_out: Arc::clone(&self.bus_out),
            pre: vec![0.0; BUS_FRAMES],
            a1: [Tpt::default(); MAXB],
            a2: [Tpt::default(); MAXB],
            c1: [Tpt::default(); MAXB],
            c2: [Tpt::default(); MAXB],
            ac: [Coef::default(); MAXB],
            sc: [Coef::default(); MAXB],
            env: [0.0; MAXB],
            cenv: [0.0; MAXB],
            rel: [0.0; MAXB],
            hp_mod: Tpt::default(),
            hp_noise: Tpt::default(),
            sib_env: 0.0,
            car_env: 0.0,
            prev: 0.0,
            talker: Talker::new(),
            synth: Synth::new(),
            hiss: Hiss::new(0xBEEF_1234),
        }))
    }
}

/// A talking robot: a buzz through vowel formants with noise bursts, the built-in modulator.
struct Talker {
    t: f32,
    phase: f32,
    formants: Formants,
    hiss: Hiss,
    hp: Tpt,
    hpc: Coef,
    vowel: f32,
    amp: f32,
    count: u32,
}

/// (vowel position, starts with a noise burst) per syllable.
const PHRASE: [(f32, bool); 10] = [(0.0, true), (1.0, false), (2.0, true), (3.0, false), (4.0, true), (3.0, false), (2.0, false), (1.0, true), (0.0, false), (0.0, true)];
const SYLLABLE: f32 = 0.38;

impl Talker {
    fn new() -> Talker {
        Talker { t: 0.0, phase: 0.0, formants: Formants::default(), hiss: Hiss::new(0x5eed), hp: Tpt::default(), hpc: Coef::default(), vowel: 0.0, amp: 0.0, count: 0 }
    }

    #[inline]
    fn next(&mut self, sr: f32) -> f32 {
        self.t += 1.0 / sr;
        let syl = (self.t / SYLLABLE) as usize % PHRASE.len();
        let u = self.t % SYLLABLE;
        let (vowel, fric) = PHRASE[syl];
        let voiced_from = if fric { 0.07 } else { 0.0 };
        let voiced = u >= voiced_from && u < SYLLABLE - 0.05;
        if self.count % 32 == 0 {
            self.formants.tune(vowel_formants(self.vowel), sr);
            self.hpc = Coef::new(5500.0, 0.7, sr);
        }
        self.count = self.count.wrapping_add(1);
        slew(&mut self.vowel, vowel, coef_for(0.04, sr));
        slew(&mut self.amp, if voiced { 1.0 } else { 0.0 }, coef_for(0.012, sr));
        let f0 = 105.0 + 14.0 * (self.t * 3.3).sin();
        let dt = f0 / sr;
        self.phase = (self.phase + dt).fract();
        let buzz = kit::saw(self.phase, dt) + self.hiss.next() * 0.02;
        let v = self.formants.run(buzz) * 0.45 * self.amp;
        let burst = if fric && u < voiced_from { 1.0 } else { 0.0 };
        let n = self.hp.run(self.hiss.next(), &self.hpc).2 * 0.35 * burst;
        v + n
    }
}

/// The built-in carrier: up to eight held notes, each with its own phase and a short envelope.
struct Synth {
    phase: Vec<[f32; 3]>,
    env: Vec<f32>,
    held: [bool; 128],
    voices: [(u8, f32); VOICES],
    count: usize,
    hiss: Hiss,
}

impl Synth {
    fn new() -> Synth {
        Synth { phase: vec![[0.0; 3]; 128], env: vec![0.0; 128], held: [false; 128], voices: [(0, 0.0); VOICES], count: 0, hiss: Hiss::new(0x77) }
    }

    /// At the start of a block: which notes sound, and at what step per sample.
    fn prepare(&mut self, keys: &[AtomicU8; 128], octave: i32, semis: f32, sr: f32) {
        self.count = 0;
        for n in 0..128 {
            self.held[n] = keys[n].load(Ordering::Relaxed) > 0;
            if (self.held[n] || self.env[n] > 0.001) && self.count < VOICES {
                let hz = kit::midi_hz(n as f32 + octave as f32 * 12.0 + semis);
                self.voices[self.count] = (n as u8, (hz / sr).clamp(1e-5, 0.45));
                self.count += 1;
            }
        }
    }

    #[inline]
    fn next(&mut self, wave: i32, breath: f32, rise: f32, fall: f32) -> f32 {
        let mut s = 0.0;
        let mut any = 0.0f32;
        for v in 0..self.count {
            let (n, dt) = self.voices[v];
            let n = n as usize;
            let target = if self.held[n] { 1.0 } else { 0.0 };
            let coef = if target > self.env[n] { rise } else { fall };
            slew(&mut self.env[n], target, coef);
            let e = self.env[n];
            any = any.max(e);
            let p = &mut self.phase[n];
            let w = match wave {
                1 => {
                    p[0] = (p[0] + dt).fract();
                    kit::square(p[0], dt)
                }
                2 => {
                    p[0] = (p[0] + dt * 0.996).fract();
                    p[1] = (p[1] + dt).fract();
                    p[2] = (p[2] + dt * 1.004).fract();
                    (kit::saw(p[0], dt) + kit::saw(p[1], dt) + kit::saw(p[2], dt)) * 0.4
                }
                _ => {
                    p[0] = (p[0] + dt).fract();
                    kit::saw(p[0], dt)
                }
            };
            s += w * e;
        }
        (s * 0.5 + self.hiss.next() * breath * 0.3 * any.min(1.0)).clamp(-4.0, 4.0)
    }
}

struct Proc {
    t: Arc<Table<NP>>,
    sh: Arc<Shared>,
    mod_reader: SourceReader,
    car_reader: SourceReader,
    mod_buf: Vec<f32>,
    car_buf: Vec<f32>,
    gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    formant_cv: Arc<AtomicF32>,
    mix_cv: Arc<AtomicF32>,
    pitch_cv: Arc<AtomicF32>,
    hold_gate: GateJack,
    bus_out: Arc<Mutex<Vec<f32>>>,
    pre: Vec<f32>,
    a1: [Tpt; MAXB],
    a2: [Tpt; MAXB],
    c1: [Tpt; MAXB],
    c2: [Tpt; MAXB],
    ac: [Coef; MAXB],
    sc: [Coef; MAXB],
    env: [f32; MAXB],
    cenv: [f32; MAXB],
    /// Release coefficient per band.
    rel: [f32; MAXB],
    hp_mod: Tpt,
    hp_noise: Tpt,
    sib_env: f32,
    car_env: f32,
    prev: f32,
    talker: Talker,
    synth: Synth,
    hiss: Hiss,
}

impl AudioProcessor for Proc {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        buffer.fill(0.0);
        let channels = channels.max(1);
        let frames = (buffer.len() / channels).min(self.pre.len());
        if frames == 0 || !sr.is_finite() || sr < 8000.0 {
            return;
        }
        // The two source blocks, copied into scratch that was sized at construction.
        let (m_src, c_src) = (self.sh.modulator.load(Ordering::Relaxed), self.sh.carrier.load(Ordering::Relaxed));
        let (mut mod_buf, mut car_buf) = (std::mem::take(&mut self.mod_buf), std::mem::take(&mut self.car_buf));
        mod_buf.clear();
        mod_buf.extend_from_slice(self.mod_reader.read(m_src));
        car_buf.clear();
        car_buf.extend_from_slice(self.car_reader.read(c_src));
        let (ext_mod, ext_car) = (m_src != NO_SOURCE, c_src != NO_SOURCE);

        let t = Arc::clone(&self.t);
        let modern = t.get(P_MODE) == 1;
        let nb = BAND_COUNTS[t.get(P_BANDS) as usize % BAND_COUNTS.len()];
        let semis = t.get(P_FORMANT) as f32 + self.formant_cv.get().clamp(-1.0, 1.0) * 12.0;
        let shift = 2f32.powf(semis / 12.0);
        let (lo, hi) = if modern { (80.0f32, 12_000.0f32) } else { (140.0, 5_500.0) };
        let octaves = (hi / lo).log2();
        let bw = octaves / nb as f32;
        // Overlapping fourth-order bands: two band-passes in series, a little wider than the spacing.
        let q = (0.75 / (2f32.powf(bw / 2.0) - 2f32.powf(-bw / 2.0))).max(0.8);
        let release = t.get(P_RELEASE) as f32 * 0.005;
        for k in 0..nb {
            let fc = lo * (hi / lo).powf((k as f32 + 0.5) / nb as f32);
            self.ac[k] = Coef::new(fc.min(sr * 0.45), q, sr);
            self.sc[k] = Coef::new((fc * shift).min(sr * 0.45), q, sr);
            let slow = if modern { 1.0 + 1.2 * (1.0 - k as f32 / nb as f32) } else { 1.0 };
            self.rel[k] = coef_for(release * slow, sr);
        }
        let attack = coef_for(if modern { 0.0015 } else { 0.003 }, sr);
        let norm_fall = coef_for(0.03, sr);
        let hold = t.get(P_HOLD) == 1 || {
            self.hold_gate.poll();
            self.hold_gate.gate()
        };
        let sib = t.get(P_SIB) as f32 / 100.0;
        let breath = t.get(P_BREATH) as f32 / 100.0;
        let wave = t.get(P_WAVE);
        let width = t.get(P_WIDTH) as f32 / 100.0;
        let mix = (t.get(P_MIX) as f32 / 100.0 + self.mix_cv.get()).clamp(0.0, 1.0);
        let out_gain = (self.gain.0.get() + self.gain.1.get()).clamp(0.0, 1.0);
        let hpm = Coef::new(6000.0, 0.7, sr);
        let hpn = Coef::new(5000.0, 0.7, sr);
        let sib_att = coef_for(0.001, sr);
        let sib_rel = coef_for(0.015, sr);
        let car_fall = coef_for(0.05, sr);
        let wet_gain = if modern { 0.9 } else { 2.6 };
        let (rise, fall) = (coef_for(0.01, sr), coef_for(0.06, sr));
        if !ext_car {
            let semis_cv = self.pitch_cv.get().clamp(-1.0, 1.0) * crate::modbus::VOCT_SEMITONES_PER_UNIT;
            self.synth.prepare(&self.sh.keys, t.get(P_OCTAVE), semis_cv, sr);
        }
        let (mut in_peak, mut out_peak) = (0.0f32, 0.0f32);
        for n in 0..frames {
            let m = if ext_mod { mod_buf.get(n).copied().unwrap_or(0.0) } else { self.talker.next(sr) };
            let c = if ext_car { car_buf.get(n).copied().unwrap_or(0.0) } else { self.synth.next(wave, breath, rise, fall) };
            in_peak = in_peak.max(m.abs());
            let pm = if modern { m - 0.6 * self.prev } else { m };
            self.prev = m;
            let (mut wl, mut wr) = (0.0f32, 0.0f32);
            for k in 0..nb {
                let b = self.a2[k].run(self.a1[k].run(pm, &self.ac[k]).1, &self.ac[k]).1;
                if !hold {
                    let r = b.abs() * 1.5708;
                    let coef = if r > self.env[k] { attack } else { self.rel[k] };
                    self.env[k] += (r - self.env[k]) * coef;
                }
                let mut cb = self.c2[k].run(self.c1[k].run(c, &self.sc[k]).1, &self.sc[k]).1;
                if modern {
                    // Carrier whitening: peak follower with an instant attack, so a note's first cycle is not amplified.
                    let a = cb.abs() * 1.5708;
                    if a > self.cenv[k] {
                        self.cenv[k] = a;
                    } else {
                        self.cenv[k] += (a - self.cenv[k]) * norm_fall;
                    }
                    cb /= self.cenv[k] + 0.002;
                    cb = cb.clamp(-2.0, 2.0);
                }
                let o = cb * self.env[k];
                // Alternate bands left and right.
                let odd = k % 2 == 1;
                let (gl, gr) = if odd { (1.0 - width * 0.8, 1.0) } else { (1.0, 1.0 - width * 0.8) };
                wl += o * gl;
                wr += o * gr;
            }
            // Sibilance: the top of the modulator drives noise.
            let hf = self.hp_mod.run(m, &hpm).2.abs() * 1.5708;
            if !hold {
                let coef = if hf > self.sib_env { sib_att } else { sib_rel };
                self.sib_env += (hf - self.sib_env) * coef;
            }
            // The hiss only sounds while there is a carrier: with nothing held the vocoder is silent.
            let ca = c.abs();
            if ca > self.car_env {
                self.car_env = ca;
            } else {
                self.car_env += (ca - self.car_env) * car_fall;
            }
            let present = (self.car_env * 20.0).min(1.0);
            let noise = self.hp_noise.run(self.hiss.next(), &hpn).2 * self.sib_env * sib * 2.0 * present;
            let dry = m.clamp(-1.0, 1.0);
            let l = ((dry * (1.0 - mix) + (wl * wet_gain + noise) * mix)).tanh();
            let r = ((dry * (1.0 - mix) + (wr * wet_gain + noise) * mix)).tanh();
            out_peak = out_peak.max(l.abs()).max(r.abs());
            self.pre[n] = (l + r) * 0.5;
            let frame = &mut buffer[n * channels..(n + 1) * channels];
            if channels == 1 {
                frame[0] = (l + r) * 0.5 * out_gain;
            } else {
                frame[0] = l * out_gain;
                frame[1] = r * out_gain;
            }
        }
        publish(&self.bus_out, &self.pre[..frames]);
        for k in 0..nb {
            self.sh.bands[k].set(self.env[k]);
        }
        self.sh.in_level.set(in_peak.min(1.0));
        self.sh.out_level.set(out_peak.min(1.0));
        self.mod_buf = mod_buf;
        self.car_buf = car_buf;
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(VocoderApp::new(ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    struct Rig {
        app: VocoderApp,
        modbus: Arc<ModBus>,
        bus: Arc<AudioBus>,
        feed_mod: Arc<Mutex<Vec<f32>>>,
        feed_car: Arc<Mutex<Vec<f32>>>,
        proc: Box<dyn AudioProcessor>,
        t: f32,
    }

    fn rig() -> Rig {
        let modbus = Arc::new(ModBus::new());
        let bus = Arc::new(AudioBus::new());
        let feed_mod = bus.register("Test Modulator");
        let feed_car = bus.register("Test Carrier");
        let mut app = VocoderApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::clone(&bus));
        let proc = app.audio_processor().unwrap();
        Rig { app, modbus, bus, feed_mod, feed_car, proc, t: 0.0 }
    }

    impl Rig {
        fn use_sources(&mut self, modulator: bool, carrier: bool) {
            if modulator {
                self.app.set_audio_input(0, self.bus.index_of("Test Modulator"));
            }
            if carrier {
                self.app.set_audio_input(1, self.bus.index_of("Test Carrier"));
            }
        }
        fn key(&mut self, note: usize, down: bool) {
            let mut i = Input::default();
            i.midi_keys.0[note] = if down { 100 } else { 0 };
            self.app.tick(&i);
        }
        /// `blocks` of 512 frames; the sources get `modulator` / `carrier` (a function of the sample number).
        fn run(&mut self, blocks: usize, modulator: &dyn Fn(f32) -> f32, carrier: &dyn Fn(f32) -> f32) -> Vec<f32> {
            let mut all = Vec::new();
            let mut out = vec![0.0f32; 1024];
            for _ in 0..blocks {
                *self.feed_mod.lock().unwrap() = (0..512).map(|i| modulator(self.t + i as f32)).collect();
                *self.feed_car.lock().unwrap() = (0..512).map(|i| carrier(self.t + i as f32)).collect();
                self.t += 512.0;
                self.proc.process(&mut out, 2, SR);
                all.extend(out.chunks(2).map(|f| f[0]));
            }
            all
        }
        fn talk(&mut self, blocks: usize) -> Vec<f32> {
            self.run(blocks, &|_| 0.0, &|_| 0.0)
        }
    }

    /// Energy between `lo` and `hi` Hz (a Goertzel every 11 Hz).
    fn band(x: &[f32], lo: f32, hi: f32) -> f32 {
        (0..).map(|k| lo + k as f32 * 11.0).take_while(|f| *f < hi).map(|f| at(x, f)).sum::<f32>()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Energy of `x` at `f` Hz (Goertzel).
    fn at(x: &[f32], f: f32) -> f32 {
        let w = TAU * f / SR;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            re += v * (w * i as f32).cos();
            im -= v * (w * i as f32).sin();
        }
        (re * re + im * im) / (x.len() as f32).powi(2)
    }

    #[test]
    fn the_built_in_voice_and_synth_speak_when_a_note_is_held_and_stop_when_it_is_released() {
        let mut r = rig();
        let quiet = r.talk(10);
        assert!(rms(&quiet) < 1e-4, "no note, no carrier, no sound");
        r.key(48, true);
        let a = r.talk(120);
        assert!(a.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
        let level = rms(&a[a.len() / 2..]);
        eprintln!("vocoder talking rms {level}");
        assert!(level > 0.03 && level < 0.9, "talking level {level}");
        r.key(48, false);
        let b = r.talk(60);
        assert!(rms(&b[b.len() / 2..]) < 1e-3, "released: {}", rms(&b[b.len() / 2..]));
        // Pads play too (pad 13 is the lowest one).
        r.app.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
        assert!(rms(&r.talk(60)) > 0.01);
    }

    #[test]
    fn the_carrier_only_speaks_in_the_bands_the_modulator_fills() {
        for mode in [0, 1] {
            let mut r = rig();
            r.app.t.set(P_MODE, mode);
            r.app.t.set(P_WAVE, 0);
            r.app.t.set(P_BREATH, 0);
            r.app.t.set(P_SIB, 0);
            r.use_sources(true, false);
            r.key(45, true); // A2 = 110 Hz: its 9th harmonic is 990 Hz, its 3rd 330 Hz
            let out = r.run(80, &|i| 0.4 * (TAU * 1000.0 * i / SR).sin(), &|_| 0.0);
            let tail = &out[out.len() - 8192..];
            let (hit, miss) = (at(tail, 990.0), at(tail, 330.0));
            // The modern bands are wide (about half an octave) and whitened, so they leak more than the classic ones.
            assert!(hit > miss * if mode == 0 { 30.0 } else { 5.0 }, "mode {mode}: 990 Hz {hit:e} vs 330 Hz {miss:e}");
        }
    }

    #[test]
    fn formant_shift_moves_the_bands_up_without_moving_the_pitch() {
        let measure = |semis: i32| {
            let mut r = rig();
            r.app.t.set(P_WAVE, 0);
            r.app.t.set(P_BREATH, 0);
            r.app.t.set(P_SIB, 0);
            r.app.t.set(P_FORMANT, semis);
            r.use_sources(true, false);
            r.key(45, true);
            let out = r.run(80, &|i| 0.4 * (TAU * 1000.0 * i / SR).sin(), &|_| 0.0);
            let tail = out[out.len() - 8192..].to_vec();
            (band(&tail, 700.0, 1300.0), band(&tail, 1700.0, 2500.0), at(&tail, 110.0))
        };
        let (a_lo, a_hi, _) = measure(0);
        let (b_lo, b_hi, _) = measure(12);
        eprintln!("formant: unshifted {a_lo:e} {a_hi:e}   shifted {b_lo:e} {b_hi:e}");
        assert!(a_lo > a_hi * 5.0, "unshifted speaks at 1 kHz: {a_lo:e} {a_hi:e}");
        assert!(b_hi > a_hi * 4.0 && b_lo < a_lo * 0.3 && b_hi > b_lo, "an octave up speaks at 2 kHz: {b_lo:e} {b_hi:e}");
        // And the Formant CV does the same: +0.5 = +6 semitones moves the energy up.
        let mut r = rig();
        r.app.t.set(P_WAVE, 0);
        r.use_sources(true, false);
        r.key(45, true);
        let i = r.modbus.index_of("Vocoder: Formant").unwrap();
        r.modbus.get(i).unwrap().set(1.0);
        let out = r.run(80, &|i| 0.4 * (TAU * 1000.0 * i / SR).sin(), &|_| 0.0);
        let tail = &out[out.len() - 8192..];
        assert!(band(tail, 1700.0, 2500.0) > band(tail, 700.0, 1300.0), "the Formant jack at +1 moves the vowel up");
    }

    #[test]
    fn hold_keeps_the_last_vowel_and_without_it_the_sound_dies_with_the_modulator() {
        let run = |hold: i32| {
            let mut r = rig();
            r.app.t.set(P_WAVE, 0);
            r.use_sources(true, false);
            r.key(45, true);
            r.run(60, &|i| 0.4 * (TAU * 1000.0 * i / SR).sin(), &|_| 0.0);
            r.app.t.set(P_HOLD, hold);
            let after = r.run(80, &|_| 0.0, &|_| 0.0);
            rms(&after[after.len() - 4096..])
        };
        assert!(run(1) > 0.01, "held: {}", run(1));
        assert!(run(0) < 0.002, "not held: {}", run(0));
        // The Hold gate does the same.
        let mut r = rig();
        r.app.t.set(P_WAVE, 0);
        r.use_sources(true, false);
        r.key(45, true);
        r.run(60, &|i| 0.4 * (TAU * 1000.0 * i / SR).sin(), &|_| 0.0);
        let g = r.modbus.index_of("Vocoder: Hold").unwrap();
        r.modbus.get(g).unwrap().set(1.0);
        let after = r.run(80, &|_| 0.0, &|_| 0.0);
        assert!(rms(&after[after.len() - 4096..]) > 0.01);
    }

    #[test]
    fn sibilance_adds_a_hiss_where_the_carrier_has_no_energy_and_only_while_a_carrier_sounds() {
        // A 100 Hz carrier has nothing above a few hundred Hz; the modulator's 8 kHz "s" has to come from the noise path.
        let hiss = |sib: i32, carrier: bool| {
            let mut r = rig();
            r.app.t.set(P_SIB, sib);
            r.use_sources(true, true);
            let out = r.run(80, &|i| 0.4 * (TAU * 8000.0 * i / SR).sin(), &|i| if carrier { 0.5 * (TAU * 100.0 * i / SR).sin() } else { 0.0 });
            rms(&out[out.len() / 2..])
        };
        let (off, on, none) = (hiss(0, true), hiss(100, true), hiss(100, false));
        assert!(on > 0.02 && off < on * 0.3, "sibilance off {off}, on {on}");
        assert!(none < 0.002, "no carrier, no hiss: {none}");
    }

    #[test]
    fn classic_and_modern_sound_different_and_so_do_the_band_counts() {
        let render = |mode: i32, bands: i32| {
            let mut r = rig();
            r.app.t.set(P_MODE, mode);
            r.app.t.set(P_BANDS, bands);
            r.key(48, true);
            let o = r.talk(100);
            o[o.len() / 2..].to_vec()
        };
        let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.iter().map(|x| x.abs()).sum::<f32>().max(1e-6);
        let (c, m) = (render(0, 3), render(1, 3));
        assert!(rms(&c) > 0.02 && rms(&m) > 0.02);
        assert!(diff(&c, &m) > 0.15, "modes {}", diff(&c, &m));
        let (few, many) = (render(1, 0), render(1, 6));
        assert!(rms(&few) > 0.02 && rms(&many) > 0.02);
        assert!(diff(&few, &many) > 0.3, "band counts {}", diff(&few, &many));
    }

    #[test]
    fn any_app_can_be_the_carrier_and_the_mix_blends_back_to_the_modulator() {
        let mut r = rig();
        r.use_sources(true, true);
        let out = r.run(80, &|i| 0.3 * (TAU * 330.0 * i / SR).sin(), &|i| 0.4 * (TAU * 220.0 * i / SR).sin() + 0.2 * (TAU * 330.0 * i / SR).sin());
        assert!(rms(&out[out.len() / 2..]) > 0.005, "{}", rms(&out[out.len() / 2..]));
        // A silent modulator silences an external carrier.
        let out = r.run(120, &|_| 0.0, &|i| 0.4 * (TAU * 220.0 * i / SR).sin());
        assert!(rms(&out[out.len() - 4096..]) < 0.002);
        // Mix 0 is the modulator itself.
        let mut r = rig();
        r.app.t.set(P_MIX, 0);
        r.use_sources(true, false);
        let m = |i: f32| 0.2 * (TAU * 300.0 * i / SR).sin();
        let out = r.run(10, &m, &|_| 0.0);
        let want: Vec<f32> = (0..out.len()).map(|i| m(i as f32).tanh()).collect();
        let err = out.iter().zip(&want).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(err < 1e-3, "{err}");
    }

    #[test]
    fn the_pitch_jack_the_octave_row_and_the_carrier_waves_change_the_carrier() {
        // A broadband modulator makes every band speak. A 440 Hz carrier has only the even multiples of 220 Hz; a 220 Hz
        // carrier has the odd ones too.
        let odd_over_even = |setup: &dyn Fn(&mut Rig)| {
            let mut r = rig();
            r.app.t.set(P_WAVE, 0);
            r.app.t.set(P_BREATH, 0);
            r.app.t.set(P_SIB, 0);
            r.use_sources(true, false);
            setup(&mut r);
            r.key(57, true); // A3, 220 Hz
            let out = r.run(60, &|i| [300.0f32, 700.0, 1500.0, 3100.0, 5200.0].iter().map(|f| 0.15 * (TAU * f * i / SR).sin()).sum(), &|_| 0.0);
            let x = &out[out.len() - 8192..];
            let odd: f32 = [3.0f32, 5.0, 7.0, 9.0, 11.0].iter().map(|k| at(x, 220.0 * k)).sum();
            let even: f32 = [2.0f32, 4.0, 6.0, 8.0, 10.0].iter().map(|k| at(x, 220.0 * k)).sum();
            odd / even.max(1e-12)
        };
        let base = odd_over_even(&|_| {});
        assert!(base > 0.3, "a 220 Hz carrier has odd multiples: {base}");
        let up = odd_over_even(&|r| r.app.t.set(P_OCTAVE, 1));
        assert!(up < base * 0.1, "Octave +1 leaves only the even multiples: {up} vs {base}");
        let cv = odd_over_even(&|r| {
            let i = r.modbus.index_of("Vocoder: Carrier Pitch").unwrap();
            r.modbus.get(i).unwrap().set(12.0 / 60.0);
        });
        assert!(cv < base * 0.1, "+12 semitones on the pitch jack: {cv} vs {base}");
        for wave in 0..3 {
            let mut r = rig();
            r.app.t.set(P_WAVE, wave);
            r.key(48, true);
            assert!(rms(&r.talk(80)[10_000..]) > 0.02, "wave {wave}");
        }
    }

    #[test]
    fn rows_shapes_hint_screen_and_saved_settings_follow_the_contract() {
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
        assert!(matches!(r.app.slint_extra(), SlintExtra::Daw(_)));
        r.app.slint_pointer_pick(50.0, 50.0);
        r.app.slint_pointer_pick(-1.0, -1.0);
        assert_eq!(r.app.t.get(P_HOLD), 1, "a tap holds");
        r.app.t.set(P_BANDS, 5);
        r.app.t.set(P_FORMANT, -7);
        r.app.t.set(P_MODE, 0);
        r.app.t.set(P_RELEASE, 17);
        let saved = r.app.instance_params();
        let mut b = rig();
        b.app.restore_params(&saved);
        for i in 0..NP {
            assert_eq!(b.app.t.get(i), r.app.t.get(i), "{}", DEFS[i].label);
        }
        r.key(48, true);
        r.talk(30);
        let mut fb = FrameBuffer::new();
        r.app.draw(&mut fb);
        // The rows reach both sources: stepping Modulator and Carrier leaves the app's own output out.
        for row in [0, 1] {
            for _ in 0..8 {
                r.app.edit(row, 1);
                let s = if row == 0 { &r.app.sh.modulator } else { &r.app.sh.carrier };
                assert_ne!(s.load(Ordering::Relaxed), r.app.own);
            }
        }
        assert_eq!(r.app.source_name(true).is_empty(), false);
    }

    #[test]
    fn the_audio_path_allocates_nothing() {
        let mut r = rig();
        r.key(48, true);
        r.talk(8);
        r.use_sources(true, true);
        r.run(8, &|i| (i * 0.01).sin() * 0.3, &|i| (i * 0.02).sin() * 0.3);
        r.use_sources(false, false);
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut buf = vec![0.0f32; 1024];
        let ((), n) = crate::apps::studio::tests::alloc_guard::count(|| {
            for _ in 0..100 {
                r.proc.process(&mut buf, 2, SR);
            }
        });
        assert_eq!(n, 0, "the audio path made {n} allocator calls (built-in voice and synth)");
        r.use_sources(true, true);
        let ((), n) = crate::apps::studio::tests::alloc_guard::count(|| {
            for _ in 0..100 {
                r.proc.process(&mut buf, 2, SR);
            }
        });
        assert_eq!(n, 0, "the audio path made {n} allocator calls (external sources)");
    }
}
