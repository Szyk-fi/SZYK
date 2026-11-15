//! Tuner: a chromatic tuner for the audio input or the output of any app.
//!
//! * Detection is the McLeod Pitch Method (McLeod and Wyvill, 2005): the normalised square difference function
//!   of the last 85 ms, the first peak within 90 % of the highest one, refined by parabolic interpolation. The first
//!   pass runs on a half-rate copy of the window (a 1-3-3-1 filter, then every second sample), which keeps the search
//!   cheap down to 25 Hz; the answer is then refined around the right lag on the full-rate samples. A pure tone is
//!   read to well under a cent. The search runs on the UI thread; the audio thread only copies samples into a ring.
//! * Reference sets A4 (400.0 to 480.0 Hz in half-hertz steps). Temperament: equal, just (5-limit), Pythagorean,
//!   quarter-comma meantone, Werckmeister III, Kirnberger III, Vallotti. The unequal ones are offsets in cents from
//!   equal temperament for each note above the Key note (which keeps its equal-tempered pitch), the published values.
//!   The needle shows the distance from the nearest note of that temperament. Transpose names the note for a
//!   transposing instrument (+2 for a B-flat clarinet shows the written pitch).
//! * Views: Needle (a gauge, +-50 cents), Strobe (three bands that drift right when sharp and left when flat; the
//!   bands move 1, 2 and 4 times as fast so a cent can be seen), or Both. Tap the screen to change view.
//! * Tone: a sine at a chosen note (the Tone row, the Tone gate jack or a held pad: C4 up) at the reference pitch
//!   and temperament, to tune by ear. Jacks: Reference (CV: +-1 moves A4 by +-20 Hz), Tone (gate); out: V/Oct Out
//!   (the detected pitch, 0 = middle C), Cents (+-50 cents = +-1), In Tune (gate, within 5 cents) and Signal.
//!
//! Audio thread: the ring is a primed mutex taken with `try_lock`; everything else is atomics and locals.

use crate::app::{App, Input, RowShape, SlintExtra};
use crate::apps::kids_kit::{self as kit, Size2};
use crate::apps::voice_kit::{coef_for, hardware_input, publish, slew, step_source, Def, SourceReader, Table};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, BUS_FRAMES, NO_SOURCE};
use crate::display::{FrameBuffer, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::{GateJack, ModBus, VOCT_SEMITONES_PER_UNIT};
use crate::app::music_scales::ROOT_NAMES;
use crate::util::AtomicF32;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const NAME: &str = "Tuner";
pub const ID: &str = "tuner";
const RING: usize = 16_384;
/// Samples the search looks at (85 ms at 48 kHz).
const WINDOW: usize = 4096;
const IN_TUNE_CENTS: f32 = 5.0;

const P_REF: usize = 0;
const P_TEMP: usize = 1;
const P_KEY: usize = 2;
const P_TRANSPOSE: usize = 3;
const P_VIEW: usize = 4;
const P_THRESH: usize = 5;
const P_TONE: usize = 6;
const P_HOLD: usize = 7;
const NP: usize = 8;

static DEFS: [Def; NP] = [
    Def { label: "Reference", min: 4000, max: 4800, default: 4400, step: 5, wrap: false },
    Def { label: "Temperament", min: 0, max: 6, default: 0, step: 1, wrap: true },
    Def { label: "Key", min: 0, max: 11, default: 0, step: 1, wrap: true },
    Def { label: "Transpose", min: -12, max: 12, default: 0, step: 1, wrap: false },
    Def { label: "View", min: 0, max: 2, default: 0, step: 1, wrap: true },
    Def { label: "Threshold", min: -60, max: -20, default: -45, step: 5, wrap: false },
    Def { label: "Tone", min: 0, max: 49, default: 0, step: 1, wrap: false },
    Def { label: "Hold", min: 0, max: 1, default: 0, step: 1, wrap: true },
];

const VIEWS: [&str; 3] = ["Needle", "Strobe", "Both"];

/// Cents from equal temperament for each semitone above the Key note.
pub const TEMPERAMENTS: [(&str, [f32; 12]); 7] = [
    ("Equal", [0.0; 12]),
    ("Just (5-limit)", [0.0, 11.73, 3.91, 15.64, -13.69, -1.96, -9.78, 1.96, 13.69, -15.64, 17.60, -11.73]),
    ("Pythagorean", [0.0, -9.78, 3.91, -5.87, 7.82, -1.96, 11.73, 1.96, -7.82, 5.87, -3.91, 9.78]),
    ("Meantone 1/4", [0.0, -23.95, -6.84, 10.26, -13.69, 3.42, -20.53, -3.42, -27.37, -10.26, 6.84, -17.11]),
    ("Werckmeister III", [0.0, -9.78, -7.82, -5.87, -9.78, -1.96, -11.73, -3.91, -7.82, -11.73, -3.91, -7.82]),
    ("Kirnberger III", [0.0, -9.78, -6.84, -5.87, -13.69, -1.96, -9.78, -3.42, -7.82, -10.26, -3.91, -11.73]),
    ("Vallotti", [0.0, -5.87, -3.91, -1.96, -7.82, 1.96, -7.82, -1.96, -3.91, -5.87, -1.96, -9.78]),
];

/// The frequency of MIDI note `n` with A4 at `a4` Hz in `temperament` on `key`.
pub fn note_hz(n: i32, a4: f32, temperament: usize, key: i32) -> f32 {
    let off = TEMPERAMENTS[temperament % TEMPERAMENTS.len()].1[(n - key).rem_euclid(12) as usize];
    a4 * 2f32.powf((n - 69) as f32 / 12.0 + off / 1200.0)
}

/// The note of the temperament nearest to `f`: `(note, its frequency, cents of f from it)`.
pub fn nearest(f: f32, a4: f32, temperament: usize, key: i32) -> (i32, f32, f32) {
    let s = 69.0 + 12.0 * (f / a4).log2();
    let base = s.floor() as i32;
    let mut best = (base, note_hz(base, a4, temperament, key), f32::MAX);
    for n in base - 1..=base + 2 {
        let t = note_hz(n, a4, temperament, key);
        let c = 1200.0 * (f / t).log2();
        if c.abs() < best.2.abs() || best.2 == f32::MAX {
            best = (n, t, c);
        }
    }
    best
}

/// The McLeod Pitch Method on `w` (full-rate samples). Returns `(frequency, clarity)` of the first strong
/// peak of the normalised square difference function, or `None` for noise and silence.
pub fn detect(w: &[f32], sr: f32, dec: &mut Vec<f32>, nsdf: &mut Vec<f32>, min_hz: f32, max_hz: f32) -> Option<(f32, f32)> {
    let n = w.len() / 2;
    if n < 256 || sr < 8000.0 {
        return None;
    }
    dec.clear();
    for i in 0..n {
        let a = if i == 0 { w[0] } else { w[2 * i - 1] };
        let d = w.get(2 * i + 2).copied().unwrap_or(w[2 * i + 1]);
        dec.push((a + 3.0 * w[2 * i] + 3.0 * w[2 * i + 1] + d) * 0.125);
    }
    let sd = sr * 0.5;
    let tau_max = ((sd / min_hz) as usize).min(n * 3 / 5);
    let tau_min = ((sd / max_hz) as usize).max(2);
    nsdf.clear();
    nsdf.resize(tau_max + 2, 0.0);
    let mut m: f32 = 2.0 * dec.iter().map(|x| x * x).sum::<f32>();
    for tau in 0..tau_max + 2 {
        if tau > 0 {
            m -= dec[tau - 1] * dec[tau - 1] + dec[n - tau] * dec[n - tau];
        }
        let r: f32 = dec[..n - tau].iter().zip(&dec[tau..]).map(|(a, b)| a * b).sum();
        nsdf[tau] = if m > 1e-9 { 2.0 * r / m } else { 0.0 };
    }
    // The peak of every positive lobe after the first one.
    let mut peaks = [(0.0f32, 0.0f32); 48];
    let mut count = 0;
    let mut tau = 1;
    while tau <= tau_max && nsdf[tau] > 0.0 {
        tau += 1;
    }
    while tau <= tau_max && count < peaks.len() {
        while tau <= tau_max && nsdf[tau] <= 0.0 {
            tau += 1;
        }
        if tau > tau_max {
            break;
        }
        let mut best = tau;
        while tau <= tau_max && nsdf[tau] > 0.0 {
            if nsdf[tau] > nsdf[best] {
                best = tau;
            }
            tau += 1;
        }
        if best >= tau_min {
            let (a, b, c) = (nsdf[best - 1], nsdf[best], nsdf[best + 1]);
            let denom = a - 2.0 * b + c;
            let shift = if denom.abs() > 1e-12 { (0.5 * (a - c) / denom).clamp(-1.0, 1.0) } else { 0.0 };
            peaks[count] = (best as f32 + shift, b - 0.25 * (a - c) * shift);
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    let highest = peaks[..count].iter().fold(0.0f32, |h, p| h.max(p.1));
    let (coarse, clarity) = *peaks[..count].iter().find(|p| p.1 >= 0.9 * highest)?;
    // Refine around 2 * coarse on the full-rate samples.
    let centre = (coarse * 2.0).round() as i64;
    let full = |t: i64| -> f32 {
        let t = t.max(1) as usize;
        if t >= w.len() {
            return 0.0;
        }
        let (mut r, mut mm) = (0.0f32, 0.0f32);
        for j in 0..w.len() - t {
            r += w[j] * w[j + t];
            mm += w[j] * w[j] + w[j + t] * w[j + t];
        }
        if mm > 1e-9 { 2.0 * r / mm } else { 0.0 }
    };
    let vals: [f32; 7] = std::array::from_fn(|k| full(centre - 3 + k as i64));
    let (mut bi, mut bv) = (0, f32::MIN);
    for (k, v) in vals.iter().enumerate() {
        if *v > bv {
            bv = *v;
            bi = k;
        }
    }
    let tau_full = if bi == 0 || bi == 6 {
        coarse * 2.0
    } else {
        let (a, b, c) = (vals[bi - 1], vals[bi], vals[bi + 1]);
        let denom = a - 2.0 * b + c;
        let shift = if denom.abs() > 1e-12 { (0.5 * (a - c) / denom).clamp(-1.0, 1.0) } else { 0.0 };
        (centre - 3 + bi as i64) as f32 + shift
    };
    (tau_full > 1.0).then(|| (sr / tau_full, clarity.clamp(0.0, 1.0)))
}

struct Ring {
    buf: Vec<f32>,
    written: u64,
}

/// What the UI thread found, read by the audio thread for the CV outputs.
struct Found {
    /// Hz of the detected pitch, 0 for none.
    freq: AtomicF32,
    cents: AtomicF32,
    note: AtomicI32,
    signal: AtomicBool,
    level_db: AtomicF32,
    rate: AtomicF32,
    /// A pad held for the tone: its note, or -1.
    pad: AtomicI32,
    /// The note the tone plays now, or -1 (for the screen).
    tone: AtomicI32,
}

pub struct TunerApp {
    t: Arc<Table<NP>>,
    found: Arc<Found>,
    ring: Arc<Mutex<Ring>>,
    bus: Arc<AudioBus>,
    own: usize,
    source: Arc<AtomicUsize>,
    modbus: Arc<ModBus>,
    mixer_gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    tone_gate: GateJack,
    ref_cv: Arc<AtomicF32>,
    src: [usize; 4],
    bus_out: Arc<Mutex<Vec<f32>>>,
    menu: bool,
    row: usize,
    taken: bool,
    down: bool,
    // The search, on the UI thread.
    win: Vec<f32>,
    dec: Vec<f32>,
    nsdf: Vec<f32>,
    last_written: u64,
    history: Vec<f32>,
    last_note: i32,
    misses: u32,
    // What the screen shows.
    needle: f32,
    strobe: f32,
    shown_note: i32,
    shown_hz: f32,
    shown_target: f32,
    shown_cents: f32,
}

impl TunerApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        let bus_out = bus.register(NAME);
        let own = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        let mixer_gain = mixer.register(NAME, &modbus);
        let tone_gate = GateJack::register(&modbus, "Tuner: Tone");
        let ref_cv = modbus.register("Tuner: Reference");
        let names = ["V/Oct Out", "Cents", "In Tune", "Signal"];
        let src = std::array::from_fn(|i| modbus.declare_source(ID, &format!("{NAME}: {}", names[i])).unwrap_or(usize::MAX));
        let found = Found {
            freq: AtomicF32::new(0.0),
            cents: AtomicF32::new(0.0),
            note: AtomicI32::new(69),
            signal: AtomicBool::new(false),
            level_db: AtomicF32::new(-120.0),
            rate: AtomicF32::new(48_000.0),
            pad: AtomicI32::new(-1),
            tone: AtomicI32::new(-1),
        };
        let source = hardware_input(&bus);
        TunerApp {
            t: Arc::new(Table::new(&DEFS)),
            found: Arc::new(found),
            ring: Arc::new(crate::util::primed_mutex(Ring { buf: vec![0.0; RING], written: 0 })),
            bus,
            own,
            source: Arc::new(AtomicUsize::new(source)),
            modbus,
            mixer_gain,
            tone_gate,
            ref_cv,
            src,
            bus_out,
            menu: false,
            row: 0,
            taken: false,
            down: false,
            win: vec![0.0; WINDOW],
            dec: Vec::with_capacity(WINDOW / 2),
            nsdf: Vec::with_capacity(WINDOW),
            last_written: 0,
            history: Vec::with_capacity(8),
            last_note: i32::MIN,
            misses: 0,
            needle: 0.0,
            strobe: 0.0,
            shown_note: 69,
            shown_hz: 0.0,
            shown_target: 0.0,
            shown_cents: 0.0,
        }
    }

    fn a4(&self) -> f32 {
        self.t.get(P_REF) as f32 / 10.0 + self.ref_cv.get().clamp(-1.0, 1.0) * 20.0
    }

    fn show(&self, i: usize) -> String {
        let v = self.t.get(i);
        match i {
            P_REF => format!("{:.1} Hz", v as f32 / 10.0),
            P_TEMP => TEMPERAMENTS[v as usize % TEMPERAMENTS.len()].0.into(),
            P_KEY => ROOT_NAMES[v as usize % 12].into(),
            P_TRANSPOSE => format!("{v:+} st"),
            P_VIEW => VIEWS[v as usize % 3].into(),
            P_THRESH => format!("{v} dB"),
            P_TONE => if v == 0 { "Off".into() } else { crate::util::note_name(34 + v) },
            _ => (if v == 1 { "On" } else { "Off" }).into(),
        }
    }

    /// Takes one look at the ring: the UI thread's half of the detection.
    pub fn analyse(&mut self) {
        let written = {
            let Ok(r) = self.ring.try_lock() else { return };
            if r.written < WINDOW as u64 {
                return;
            }
            if r.written - self.last_written < 768 {
                return;
            }
            let end = r.written;
            for (k, w) in self.win.iter_mut().enumerate() {
                *w = r.buf[((end - WINDOW as u64 + k as u64) % RING as u64) as usize];
            }
            end
        };
        self.last_written = written;
        let rms = (self.win[WINDOW - 1024..].iter().map(|x| x * x).sum::<f32>() / 1024.0).sqrt();
        let db = 20.0 * (rms + 1e-9).log10();
        self.found.level_db.set(db);
        let sr = self.found.rate.get();
        let found = if db >= self.t.get(P_THRESH) as f32 { detect(&self.win, sr, &mut self.dec, &mut self.nsdf, 25.0, 4200.0) } else { None };
        match found {
            Some((f, c)) if c >= 0.85 => {
                self.misses = 0;
                let (note, target, cents) = nearest(f, self.a4(), self.t.get(P_TEMP) as usize, self.t.get(P_KEY));
                if note != self.last_note {
                    self.history.clear();
                    self.last_note = note;
                }
                if self.history.len() == 5 {
                    self.history.remove(0);
                }
                self.history.push(cents);
                let mut sorted = self.history.clone();
                sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let median = sorted[sorted.len() / 2];
                let fo = &self.found;
                fo.freq.set(f);
                fo.cents.set(median);
                fo.note.store(note, Ordering::Relaxed);
                fo.signal.store(true, Ordering::Relaxed);
                self.shown_note = note;
                self.shown_hz = f;
                self.shown_target = target;
                self.shown_cents = median;
            }
            _ => {
                self.misses += 1;
                if self.misses > 8 && self.t.get(P_HOLD) == 0 {
                    self.found.signal.store(false, Ordering::Relaxed);
                    self.found.freq.set(0.0);
                }
            }
        }
    }

    fn signal(&self) -> bool {
        self.found.signal.load(Ordering::Relaxed)
    }

    fn screen(&self, fb: &mut FrameBuffer) {
        let (bg, panel, dim) = (kit::rgb(11, 8, 5), kit::rgb(38, 30, 20), kit::rgb(168, 148, 118));
        let (green, amber, red) = (kit::rgb(110, 255, 160), kit::rgb(255, 196, 96), kit::rgb(255, 98, 82));
        let brass = kit::rgb(214, 168, 84);
        kit::clear(fb, bg);
        // A brass name plate, like the badge on a stage tuner.
        kit::round_rect(fb, 8, 4, 104, 24, 5, brass);
        kit::outline(fb, 8, 4, 104, 24, 5, 1, kit::rgb(255, 226, 150));
        kit::text(fb, "TUNER", 60, 8, Size2::Medium, kit::rgb(30, 20, 8), 0);
        let src = self.bus.source_name(self.source.load(Ordering::Relaxed));
        kit::text(fb, &format!("{src}   A4 {:.1}   {}", self.a4(), TEMPERAMENTS[self.t.get(P_TEMP) as usize % 7].0), WIDTH as i32 - 12, 10, Size2::Small, dim, 1);
        let live = self.signal();
        let cents = if live { self.shown_cents } else { 0.0 };
        let colour = if !live { dim } else if cents.abs() <= IN_TUNE_CENTS { green } else if cents.abs() <= 20.0 { amber } else { red };
        // Flat and sharp lamps either side of the note, like a pedal tuner.
        for (lx, lit, tag) in [(176, live && cents < -IN_TUNE_CENTS, "FLAT"), (464, live && cents > IN_TUNE_CENTS, "SHARP")] {
            kit::circle(fb, lx, 66, 11, kit::blend(bg, panel, 0.9));
            kit::circle(fb, lx, 66, 8, if lit { colour } else { kit::blend(panel, bg, 0.3) });
            kit::text(fb, tag, lx, 84, Size2::Small, if lit { colour } else { dim }, 0);
        }
        if live && cents.abs() <= IN_TUNE_CENTS {
            kit::rect(fb, 260, 121, 120, 3, green);
        }
        if live {
            let name = crate::util::note_name(self.shown_note + self.t.get(P_TRANSPOSE));
            kit::text(fb, &name, 320, 34, Size2::Huge, colour, 0);
            kit::text(fb, &format!("{:.2} Hz   target {:.2}   {:+.1} ct", self.shown_hz, self.shown_target, cents), 320, 104, Size2::Small, dim, 0);
        } else {
            kit::text(fb, "--", 320, 34, Size2::Huge, kit::blend(bg, dim, 0.6), 0);
            kit::text(fb, if self.source.load(Ordering::Relaxed) == NO_SOURCE { "pick a Source in the menu (R1)" } else { "play a note" }, 320, 104, Size2::Small, dim, 0);
        }
        let tone = self.found.tone.load(Ordering::Relaxed);
        if tone >= 0 {
            kit::text(fb, &format!("TONE {}", crate::util::note_name(tone + self.t.get(P_TRANSPOSE))), 12, 36, Size2::Small, amber, -1);
        }
        let view = self.t.get(P_VIEW);
        if view != 1 {
            let (cy, r) = if view == 0 { (352, 205) } else { (258, 118) };
            self.gauge(fb, 320, cy, r, colour, panel, dim, green);
        }
        if view != 0 {
            let (y0, h) = if view == 1 { (134, 56) } else { (268, 20) };
            for band in 0..3 {
                let y = y0 + band * (h + 4);
                let period = 28.0;
                let phase = self.strobe * (1 << band) as f32;
                kit::outline(fb, 37, y - 3, 566, h + 6, 3, 2, kit::blend(panel, brass, 0.55));
                kit::rect(fb, 40, y, 560, h, panel);
                let shift = (phase.rem_euclid(1.0)) * period;
                let mut x = 40.0 - period + shift;
                while x < 600.0 {
                    let (a, b) = (x.max(40.0), (x + period * 0.5).min(600.0));
                    if b > a {
                        kit::rect(fb, a as i32, y, (b - a) as i32, h, if live { colour } else { kit::blend(panel, dim, 0.4) });
                    }
                    x += period;
                }
            }
            kit::rect(fb, 319, y0 - 4, 2, 3 * (h + 4) + 4, kit::WHITE);
        }
        kit::footer(fb, "TAP: VIEW  -  PADS SOUND C4 UP  -  R1 MENU: REFERENCE, TEMPERAMENT, SOURCE", panel, dim);
    }

    #[allow(clippy::too_many_arguments)]
    fn gauge(&self, fb: &mut FrameBuffer, cx: i32, cy: i32, r: i32, colour: embedded_graphics::pixelcolor::Rgb565, panel: embedded_graphics::pixelcolor::Rgb565, dim: embedded_graphics::pixelcolor::Rgb565, green: embedded_graphics::pixelcolor::Rgb565) {
        let at = |c: f32, rad: f32| {
            let a = (c / 50.0).clamp(-1.2, 1.2) * 60f32.to_radians();
            (cx as f32 + a.sin() * rad, cy as f32 - a.cos() * rad)
        };
        for k in -50i32..=50 {
            let c = k as f32;
            if k % 2 != 0 && k.abs() > 5 {
                continue;
            }
            let big = k % 10 == 0;
            let (x0, y0) = at(c, r as f32 - if big { 16.0 } else { 7.0 });
            let (x1, y1) = at(c, r as f32);
            let col = if k.abs() as f32 <= IN_TUNE_CENTS { green } else if big { dim } else { panel };
            kit::line(fb, x0 as i32, y0 as i32, x1 as i32, y1 as i32, if big { 3 } else { 1 }, col);
        }
        for k in [-50, -25, 0, 25, 50] {
            let (x, y) = at(k as f32, r as f32 + 12.0);
            kit::text(fb, &format!("{k:+}").replace("+0", "0"), x as i32, y as i32 - 6, Size2::Small, dim, 0);
        }
        let (nx, ny) = at(self.needle, r as f32 - 22.0);
        kit::line(fb, cx, cy, nx as i32, ny as i32, 5, kit::blend(kit::rgb(11, 8, 5), colour, 0.28));
        kit::line(fb, cx, cy, nx as i32, ny as i32, 3, colour);
        kit::circle(fb, cx, cy, 10, kit::rgb(214, 168, 84));
        kit::circle(fb, cx, cy, 4, kit::rgb(30, 20, 8));
    }
}

impl App for TunerApp {
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        !self.menu
    }
    fn needs_background_audio(&self) -> bool {
        self.source.load(Ordering::Relaxed) != NO_SOURCE || self.t.get(P_TONE) != 0
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 {
            return false;
        }
        self.source.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        true
    }
    fn hint(&self) -> String {
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} R1 TUNER VIEW".into()
        } else {
            "TAP VIEW \u{B7} \u{25C0}\u{25B6} REFERENCE \u{B7} \u{2191}\u{2193} TEMPERAMENT \u{B7} R1 MENU".into()
        }
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut rows = vec![("Source".to_string(), self.bus.source_name(self.source.load(Ordering::Relaxed)), false)];
        rows.extend((0..NP).map(|i| (DEFS[i].label.to_string(), self.show(i), false)));
        rows
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let t = &self.t;
        let mut shapes = vec![crate::apps::voice_kit::source_shape(&self.bus, self.source.load(Ordering::Relaxed), &[self.own])];
        shapes.extend((0..NP).map(|i| match i {
            P_TEMP | P_KEY | P_VIEW | P_HOLD => t.choice(i),
            _ => t.slider(i),
        }));
        shapes
    }
    fn slint_selected(&self) -> usize {
        self.row
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.menu {
            return SlintExtra::None;
        }
        let mut fb = FrameBuffer::new();
        self.screen(&mut fb);
        kit::screen_extra(&fb)
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.down = false;
            return;
        }
        if !self.down && !self.menu {
            self.t.nudge(P_VIEW, 1);
        }
        self.down = true;
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        self.t.params(&[], |i| self.show(i))
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        self.t.restore(saved);
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        self.edit(index, delta);
    }
    fn tick(&mut self, input: &Input) {
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        let pad = (0..16).filter(|i| input.grid[*i]).min_by_key(|i| crate::pad_order::rank(*i));
        self.found.pad.store(pad.map_or(-1, |i| 60 + crate::pad_order::rank(i) as i32), Ordering::Relaxed);
        if self.menu {
            if input.navigation_steps != 0 {
                self.row = (self.row as i32 + input.navigation_steps.signum()).clamp(0, NP as i32) as usize;
            }
            if input.knob2 != 0 {
                self.edit(self.row, input.knob2.signum());
            }
            if input.knob2_press && self.row > 0 {
                self.t.reset(self.row - 1);
            }
        } else {
            if input.knob2 != 0 {
                self.t.nudge(P_REF, input.knob2.signum());
            }
            if input.navigation_steps != 0 {
                self.t.nudge(P_TEMP, input.navigation_steps.signum());
            }
            if input.knob2_press {
                self.t.reset(P_REF);
            }
        }
        // Ballistics: the needle chases the reading; the strobe turns at a tenth of a turn per second per cent.
        let live = self.signal();
        let target = if live { self.shown_cents } else { 0.0 };
        self.needle += (target - self.needle) * 0.35;
        if live {
            self.strobe = (self.strobe + self.shown_cents / 10.0 / 60.0).rem_euclid(1.0);
        }
    }
    fn background_tick(&mut self) {
        if self.source.load(Ordering::Relaxed) != NO_SOURCE {
            self.analyse();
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
        Some(Box::new(TunerProc {
            reader: SourceReader::new(Arc::clone(&self.bus)),
            source: Arc::clone(&self.source),
            ring: Arc::clone(&self.ring),
            found: Arc::clone(&self.found),
            t: Arc::clone(&self.t),
            tone_gate: self.tone_gate.clone(),
            ref_cv: Arc::clone(&self.ref_cv),
            gain: (Arc::clone(&self.mixer_gain.0), Arc::clone(&self.mixer_gain.1)),
            modbus: Arc::clone(&self.modbus),
            src: self.src,
            bus_out: Arc::clone(&self.bus_out),
            pre: vec![0.0; BUS_FRAMES],
            phase: 0.0,
            env: 0.0,
            tone_hz: 440.0,
            own: self.own,
        }))
    }
}

impl TunerApp {
    fn edit(&mut self, row: usize, d: i32) {
        if row == 0 {
            let s = step_source(&self.bus, self.source.load(Ordering::Relaxed), d, &[self.own]);
            self.source.store(s, Ordering::Relaxed);
        } else if row <= NP {
            self.t.nudge(row - 1, d);
        }
    }
}

struct TunerProc {
    reader: SourceReader,
    source: Arc<AtomicUsize>,
    ring: Arc<Mutex<Ring>>,
    found: Arc<Found>,
    t: Arc<Table<NP>>,
    tone_gate: GateJack,
    ref_cv: Arc<AtomicF32>,
    gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    modbus: Arc<ModBus>,
    src: [usize; 4],
    bus_out: Arc<Mutex<Vec<f32>>>,
    pre: Vec<f32>,
    phase: f32,
    env: f32,
    tone_hz: f32,
    #[allow(dead_code)]
    own: usize,
}

impl AudioProcessor for TunerProc {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        buffer.fill(0.0);
        let channels = channels.max(1);
        let frames = (buffer.len() / channels).min(self.pre.len());
        if frames == 0 || !sr.is_finite() || sr < 1000.0 {
            return;
        }
        self.found.rate.set(sr);
        let block = self.reader.read(self.source.load(Ordering::Relaxed));
        if !block.is_empty() {
            if let Ok(mut r) = self.ring.try_lock() {
                for x in block {
                    let i = (r.written % RING as u64) as usize;
                    r.buf[i] = *x;
                    r.written += 1;
                }
            }
        }
        // The tone: a held pad, else the gate jack on the chosen note (A4 when the row says Off), else the row.
        self.tone_gate.poll();
        let a4 = self.t.get(P_REF) as f32 / 10.0 + self.ref_cv.get().clamp(-1.0, 1.0) * 20.0;
        let row = self.t.get(P_TONE);
        let pad = self.found.pad.load(Ordering::Relaxed);
        let note = if pad >= 0 { pad } else if self.tone_gate.gate() { if row > 0 { 34 + row } else { 69 } } else if row > 0 { 34 + row } else { -1 };
        self.found.tone.store(note, Ordering::Relaxed);
        if note >= 0 {
            self.tone_hz = note_hz(note, a4, self.t.get(P_TEMP) as usize, self.t.get(P_KEY));
        }
        let target = if note >= 0 { 1.0 } else { 0.0 };
        let ramp = coef_for(0.012, sr);
        let gain = (self.gain.0.get() + self.gain.1.get()).clamp(0.0, 1.0);
        let dp = (self.tone_hz / sr).min(0.45);
        for n in 0..frames {
            slew(&mut self.env, target, ramp);
            self.phase = (self.phase + dp).fract();
            let y = (self.phase * TAU).sin() * self.env * 0.3;
            self.pre[n] = y;
            let frame = &mut buffer[n * channels..(n + 1) * channels];
            for s in frame.iter_mut() {
                *s = y * gain;
            }
        }
        publish(&self.bus_out, &self.pre[..frames]);
        let f = self.found.freq.get();
        let signal = self.found.signal.load(Ordering::Relaxed) && f > 0.0;
        let cents = self.found.cents.get();
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        let midi = 69.0 + 12.0 * (f.max(1.0) / 440.0).log2();
        let out = [if signal { (midi - 60.0) / VOCT_SEMITONES_PER_UNIT } else { 0.0 }, if signal { (cents / 50.0).clamp(-1.0, 1.0) } else { 0.0 }, on(signal && cents.abs() <= IN_TUNE_CENTS), on(signal)];
        for (s, v) in self.src.iter().zip(out) {
            if *s != usize::MAX {
                self.modbus.set_source(*s, v);
            }
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(TunerApp::new(ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn tone(f: f32, n: usize, harmonics: &[(f32, f32)], start: f32) -> Vec<f32> {
        (0..n).map(|i| harmonics.iter().map(|(mul, a)| a * (TAU * f * mul * (start + i as f32) / SR).sin()).sum::<f32>()).collect()
    }

    fn cents(a: f32, b: f32) -> f32 {
        1200.0 * (a / b).log2()
    }

    fn find(w: &[f32]) -> Option<(f32, f32)> {
        detect(w, SR, &mut Vec::new(), &mut Vec::new(), 25.0, 4200.0)
    }

    #[test]
    fn mcleod_reads_pure_tones_from_a_bass_string_to_a_flute_within_a_cent() {
        for f in [31.0, 41.2, 82.41, 110.0, 196.0, 261.63, 440.0, 1000.0, 1760.0, 3000.0] {
            let w = tone(f, WINDOW, &[(1.0, 0.5)], 0.0);
            let (got, clarity) = find(&w).unwrap_or_else(|| panic!("{f} Hz: nothing"));
            assert!(cents(got, f).abs() < 1.0, "{f} Hz read as {got} ({:.2} ct)", cents(got, f));
            assert!(clarity > 0.95, "{f} Hz clarity {clarity}");
        }
    }

    #[test]
    fn it_finds_the_fundamental_of_a_saw_a_weak_fundamental_and_a_detuned_tone() {
        let saw: Vec<f32> = (0..WINDOW).map(|i| ((i as f32 * 196.0 / SR).fract() * 2.0 - 1.0) * 0.4).collect();
        let (got, _) = find(&saw).unwrap();
        assert!(cents(got, 196.0).abs() < 2.0, "{got}");
        // A tone whose fundamental is weak: 150 Hz is the common period of strong 2nd, 3rd and 4th partials.
        let weak = tone(150.0, WINDOW, &[(1.0, 0.05), (2.0, 0.4), (3.0, 0.4), (4.0, 0.3)], 0.0);
        let (got, _) = find(&weak).unwrap();
        assert!(cents(got, 150.0).abs() < 3.0, "weak fundamental: {got}");
        // 23 cents flat of A3.
        let flat = 220.0 * 2f32.powf(-23.0 / 1200.0);
        let (got, _) = find(&tone(flat, WINDOW, &[(1.0, 0.3), (2.0, 0.1)], 0.0)).unwrap();
        assert!((cents(got, 220.0) + 23.0).abs() < 1.0, "{}", cents(got, 220.0));
    }

    #[test]
    fn silence_and_noise_have_no_pitch() {
        assert!(find(&vec![0.0; WINDOW]).is_none());
        let mut h = crate::apps::voice_kit::Hiss::new(7);
        let noise: Vec<f32> = (0..WINDOW).map(|_| h.next() * 0.3).collect();
        match find(&noise) {
            None => {}
            Some((_, c)) => assert!(c < 0.85, "noise should not look pitched: clarity {c}"),
        }
    }

    #[test]
    fn temperaments_move_the_target_notes_by_their_published_cents() {
        // Equal: A4 = 440 is the reference, middle C 261.63.
        assert!((note_hz(69, 440.0, 0, 0) - 440.0).abs() < 1e-3);
        assert!((note_hz(60, 440.0, 0, 0) - 261.626).abs() < 0.01);
        // Just, key C: the major third (E) is 13.69 cents under equal, the fifth (G) 1.96 over.
        let e = note_hz(64, 440.0, 1, 0);
        assert!((cents(e, note_hz(64, 440.0, 0, 0)) + 13.69).abs() < 0.01);
        assert!((cents(note_hz(67, 440.0, 1, 0), note_hz(67, 440.0, 0, 0)) - 1.96).abs() < 0.01);
        // The same table on another key: the offsets travel with the key.
        assert!((cents(note_hz(66, 440.0, 1, 2), note_hz(66, 440.0, 0, 0)) + 13.69).abs() < 0.01, "F# is D's major third");
        // Every table has the key note on the equal-tempered pitch, and a fifth within 6 cents of pure.
        for (name, t) in TEMPERAMENTS {
            assert_eq!(t[0], 0.0, "{name}");
            let fifth = 700.0 + t[7] - t[0];
            assert!((fifth - 701.955).abs() < 6.0 || name.starts_with("Meantone"), "{name}: fifth {fifth}");
        }
        // The nearest note of a temperament is chosen by cents in that temperament.
        let (n, hz, c) = nearest(e * 2f32.powf(7.0 / 1200.0), 440.0, 1, 0);
        assert_eq!(n, 64);
        assert!((hz - e).abs() < 1e-3 && (c - 7.0).abs() < 0.05, "{c}");
    }

    struct Rig {
        app: TunerApp,
        bus: Arc<AudioBus>,
        modbus: Arc<ModBus>,
        feed: Arc<Mutex<Vec<f32>>>,
        proc: Box<dyn AudioProcessor>,
        t: f32,
    }

    fn rig() -> Rig {
        let modbus = Arc::new(ModBus::new());
        let bus = Arc::new(AudioBus::new());
        let feed = bus.register("Test Voice");
        let mut app = TunerApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::clone(&bus));
        assert!(app.set_audio_input(0, bus.index_of("Test Voice")));
        let proc = app.audio_processor().unwrap();
        Rig { app, bus, modbus, feed, proc, t: 0.0 }
    }

    impl Rig {
        /// `blocks` of 512 frames of a tone, the UI looking after each.
        fn hear(&mut self, f: f32, amp: f32, blocks: usize) {
            let mut out = vec![0.0f32; 1024];
            for _ in 0..blocks {
                *self.feed.lock().unwrap() = tone(f, 512, &[(1.0, amp)], self.t);
                self.t += 512.0;
                self.proc.process(&mut out, 2, SR);
                self.app.background_tick();
                self.app.tick(&Input::default());
            }
        }
        fn source(&self, name: &str) -> f32 {
            self.modbus.peek_source(self.modbus.source_index(&format!("Tuner: {name}")).unwrap())
        }
    }

    #[test]
    fn the_whole_chain_reads_the_note_the_cents_and_drives_the_cv_outputs() {
        let mut r = rig();
        // 10 cents sharp of A4.
        r.hear(440.0 * 2f32.powf(10.0 / 1200.0), 0.5, 30);
        assert!(r.app.signal());
        assert_eq!(r.app.shown_note, 69);
        assert!((r.app.shown_cents - 10.0).abs() < 0.7, "{}", r.app.shown_cents);
        assert!((r.source("Cents") - 0.2).abs() < 0.02);
        assert!((r.source("V/Oct Out") * VOCT_SEMITONES_PER_UNIT - 9.1).abs() < 0.06, "A4 + 10 cents is 9.1 semitones over middle C");
        assert!(r.source("Signal") > 0.5 && r.source("In Tune") < 0.5);
        r.hear(440.0, 0.5, 30);
        assert!(r.source("In Tune") > 0.5, "inside 5 cents is in tune");
        // Quiet below the threshold: no signal after a moment.
        r.hear(440.0, 0.0005, 30);
        assert!(!r.app.signal() && r.source("Signal") < 0.5);
        // Hold keeps the last reading.
        r.app.t.set(P_HOLD, 1);
        r.hear(330.0, 0.5, 30);
        assert_eq!(r.app.shown_note, 64);
        r.hear(330.0, 0.0005, 30);
        assert!(r.app.signal(), "held");
    }

    #[test]
    fn the_reference_pitch_the_transposition_and_the_temperament_change_what_is_shown() {
        let mut r = rig();
        r.app.t.set(P_REF, 4320);
        r.hear(432.0, 0.5, 30);
        assert!(r.app.shown_cents.abs() < 0.7, "A=432 reads 432 as in tune: {}", r.app.shown_cents);
        r.app.t.set(P_REF, 4400);
        r.hear(432.0, 0.5, 30);
        assert!((r.app.shown_cents + 31.77).abs() < 1.0, "{}", r.app.shown_cents);
        // Reference CV moves A4: +0.5 = +10 Hz.
        r.app.t.set(P_REF, 4400);
        let i = r.modbus.index_of("Tuner: Reference").unwrap();
        r.modbus.get(i).unwrap().set(0.5);
        r.hear(450.0, 0.5, 30);
        assert!(r.app.shown_cents.abs() < 0.7, "{}", r.app.shown_cents);
        r.modbus.get(i).unwrap().set(0.0);
        // Just intonation, key C: a pure major third above C4 is in tune, an equal-tempered one is 13.7 cents sharp.
        r.app.t.set(P_TEMP, 1);
        let pure = 261.626 * 5.0 / 4.0;
        r.hear(pure, 0.5, 30);
        assert_eq!(r.app.shown_note, 64);
        assert!(r.app.shown_cents.abs() < 0.7, "{}", r.app.shown_cents);
        r.app.t.set(P_TEMP, 0);
        r.hear(pure, 0.5, 30);
        assert!((r.app.shown_cents + 13.69).abs() < 1.0, "{}", r.app.shown_cents);
        // Transpose +2 (a B-flat clarinet) writes a concert A as B.
        r.app.t.set(P_TRANSPOSE, 2);
        r.hear(440.0, 0.5, 30);
        let mut fb = FrameBuffer::new();
        r.app.draw(&mut fb);
        assert_eq!(crate::util::note_name(r.app.shown_note + 2), "B4");
    }

    #[test]
    fn the_strobe_turns_right_when_sharp_and_left_when_flat() {
        let mut r = rig();
        r.hear(440.0 * 2f32.powf(20.0 / 1200.0), 0.5, 30);
        let a = r.app.strobe;
        r.app.tick(&Input::default());
        let b = r.app.strobe;
        assert!((b - a).rem_euclid(1.0) > 0.0 && (b - a).rem_euclid(1.0) < 0.5, "sharp moves one way: {a} {b}");
        let mut r = rig();
        r.hear(440.0 * 2f32.powf(-20.0 / 1200.0), 0.5, 30);
        let a = r.app.strobe;
        r.app.tick(&Input::default());
        let b = r.app.strobe;
        assert!((b - a).rem_euclid(1.0) > 0.5, "flat moves the other: {a} {b}");
    }

    #[test]
    fn the_tone_plays_the_chosen_note_at_the_reference_from_the_row_the_gate_and_the_pads() {
        let freq = |x: &[f32]| {
            let x = &x[x.len() / 2..];
            x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 / (x.len() as f32 / SR)
        };
        let mut r = rig();
        let mut all = Vec::new();
        let mut out = vec![0.0f32; 1024];
        let mut blocks = |r: &mut Rig, n: usize| {
            all.clear();
            for _ in 0..n {
                r.proc.process(&mut out, 2, SR);
                all.extend(out.chunks(2).map(|f| f[0]));
            }
            all.clone()
        };
        assert!(blocks(&mut r, 10).iter().all(|v| v.abs() < 1e-4), "silent until asked");
        r.app.t.set(P_TONE, 69 - 34);
        let a = blocks(&mut r, 40);
        assert!((freq(&a) - 440.0).abs() < 2.0, "{}", freq(&a));
        r.app.t.set(P_REF, 4320);
        let a = blocks(&mut r, 40);
        assert!((freq(&a) - 432.0).abs() < 2.0, "{}", freq(&a));
        r.app.t.set(P_TONE, 0);
        blocks(&mut r, 20);
        let g = r.modbus.index_of("Tuner: Tone").unwrap();
        r.modbus.get(g).unwrap().set(1.0);
        let a = blocks(&mut r, 40);
        assert!((freq(&a) - 432.0).abs() < 2.0, "the gate sounds A when the row is off: {}", freq(&a));
        r.modbus.get(g).unwrap().set(0.0);
        blocks(&mut r, 20);
        r.app.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
        let a = blocks(&mut r, 40);
        let c4 = 432.0 * 2f32.powf(-9.0 / 12.0);
        assert!((freq(&a) - c4).abs() < 2.0, "pad 13 = C4: {} vs {c4}", freq(&a));
    }

    #[test]
    fn rows_shapes_hints_views_and_saved_settings_follow_the_contract() {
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
        assert!(matches!(r.app.slint_extra(), SlintExtra::Screen(_)));
        r.app.slint_pointer_pick(100.0, 100.0);
        r.app.slint_pointer_pick(100.0, 100.0);
        r.app.slint_pointer_pick(-1.0, -1.0);
        assert_eq!(r.app.t.get(P_VIEW), 1, "one tap, one view");
        for v in 0..3 {
            r.app.t.set(P_VIEW, v);
            r.hear(300.0, 0.5, 12);
            let mut fb = FrameBuffer::new();
            r.app.draw(&mut fb);
        }
        r.app.t.set(P_TEMP, 4);
        r.app.t.set(P_REF, 4155);
        let saved = r.app.instance_params();
        let mut b = rig();
        b.app.restore_params(&saved);
        assert_eq!((b.app.t.get(P_TEMP), b.app.t.get(P_REF)), (4, 4155));
        // The Source row steps through the bus' sources and skips the tuner's own output.
        let own = r.bus.index_of(NAME).unwrap();
        for _ in 0..8 {
            r.app.edit(0, 1);
            assert_ne!(r.app.source.load(Ordering::Relaxed), own);
        }
    }

    #[test]
    fn the_audio_path_allocates_nothing() {
        let mut r = rig();
        r.hear(220.0, 0.4, 8);
        r.app.t.set(P_TONE, 20);
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut buf = vec![0.0f32; 1024];
        let blocks: Vec<Vec<f32>> = (0..40).map(|k| tone(220.0, 512, &[(1.0, 0.4)], k as f32 * 512.0)).collect();
        let ((), n) = crate::apps::studio::tests::alloc_guard::count(|| {
            for b in &blocks {
                if let Ok(mut f) = r.feed.try_lock() {
                    f.clear();
                    f.extend_from_slice(b);
                }
                r.proc.process(&mut buf, 2, SR);
            }
        });
        assert_eq!(n, 0, "the audio path made {n} allocator calls");
    }
}
