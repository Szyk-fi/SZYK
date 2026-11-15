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
use crate::apps::monome_menu::{self as mm, Pal};
use embedded_graphics::{pixelcolor::Rgb565, prelude::DrawTarget};
use crate::apps::voice_kit::{coef_for, publish, slew, step_source, vowel_formants, Coef, Def, Formants, Hiss, SourceReader, Table, Tpt};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, BUS_FRAMES, NO_SOURCE};
use crate::display::{FrameBuffer, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::{GateJack, ModBus};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[path = "vocoder_presets.rs"]
pub mod presets;
#[cfg(test)]
#[path = "vocoder_preset_tests.rs"]
mod preset_tests;

pub const NAME: &str = "Vocoder";
pub const ID: &str = "vocoder";
const MAXB: usize = 32;
const BAND_COUNTS: [usize; 7] = [6, 8, 12, 16, 20, 24, 32];
const VOICES: usize = 8;
/// Modulator leveller: the level it aims for, the quietest signal it acts on (post Mod gain) and its largest boost.
const AGC_TARGET: f32 = 0.35;
const AGC_GATE: f32 = 0.01;
const AGC_MAX: f32 = 24.0;
/// A hot mic is turned down as well (to a fifth at most), so that the level of the output does not depend on the mic.
const AGC_MIN: f32 = 0.2;
/// Classic-mode carrier leveller.
const CAR_TARGET: f32 = 0.5;
const CAR_GATE: f32 = 0.003;
const CAR_MAX: f32 = 8.0;
/// Output makeup for an external (levelled) modulator.
const MAKEUP: f32 = 3.5;
/// Output limiter on the wet signal: the vocoded sum of a saw-like carrier is a train of sharp pulses (peak 10 to 25
/// times the average), so it is held under LIMIT by a gain that drops at once and recovers in LIMIT_RELEASE seconds.
const LIMIT: f32 = 1.2;
const LIMIT_RELEASE: f32 = 0.015;

/// The Preset row comes first; Mode ... Level (the 13 values a preset sets) follow in one run.
const P_PRESET: usize = 0;
const P_MODE: usize = 1;
const P_BANDS: usize = 2;
const P_FORMANT: usize = 3;
const P_RELEASE: usize = 4;
const P_SIB: usize = 5;
const P_HOLD: usize = 6;
const P_WAVE: usize = 7;
const P_BREATH: usize = 8;
const P_OCTAVE: usize = 9;
const P_WIDTH: usize = 10;
const P_MIX: usize = 11;
const P_GAIN: usize = 12;
const P_LEVEL: usize = 13;
const NP: usize = 14;

static DEFS: [Def; NP] = [
    // 0 Default, 1..=12 the factory presets, 13..=16 the user slots. Stepping skips empty slots.
    Def { label: "Preset", min: 0, max: (presets::COUNT - 1) as i32, default: 0, step: 1, wrap: true },
    Def { label: "Mode", min: 0, max: 1, default: 1, step: 1, wrap: true },
    Def { label: "Bands", min: 0, max: 6, default: 3, step: 1, wrap: false },
    Def { label: "Formant", min: -12, max: 12, default: 0, step: 1, wrap: false },
    Def { label: "Release", min: 1, max: 40, default: 8, step: 1, wrap: false },
    Def { label: "Sibilance", min: 0, max: 100, default: 50, step: 5, wrap: false },
    Def { label: "Hold", min: 0, max: 1, default: 0, step: 1, wrap: true },
    Def { label: "Carrier wave", min: 0, max: 3, default: 2, step: 1, wrap: true },
    Def { label: "Breath", min: 0, max: 100, default: 10, step: 5, wrap: false },
    Def { label: "Octave", min: -2, max: 2, default: 0, step: 1, wrap: false },
    Def { label: "Width", min: 0, max: 100, default: 40, step: 5, wrap: false },
    Def { label: "Mix", min: 0, max: 100, default: 100, step: 5, wrap: false },
    // Applied to an external modulator only (a mic or line signal is far quieter than the built-in voice).
    Def { label: "Mod gain", min: 0, max: 48, default: 12, step: 3, wrap: false },
    // Output makeup after the vocoder, before the output fader.
    Def { label: "Level", min: -12, max: 12, default: 0, step: 1, wrap: false },
];

const MODES: [&str; 2] = ["Classic", "Modern"];
const WAVES: [&str; 4] = ["Saw", "Pulse", "Super saw", "Noise"];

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
    /// The menu row whose bar a finger is on (src/touch_range.rs: touch sets, drag follows).
    bar_row: Option<usize>,
    /// The four user preset slots (saves/vocoder/user.json).
    user: [Option<[i32; presets::NV]>; presets::USER_SLOTS],
    save_dir: std::path::PathBuf,
    /// Next slot to overwrite when all four are full.
    save_next: usize,
    /// A short message on the hint line (saved, ...), counted down in ticks.
    notice: String,
    notice_ticks: u32,
}

impl VocoderApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        let bus_out = bus.register(NAME);
        let own = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        let mixer_gain = mixer.register(NAME, &modbus);
        let mut app = VocoderApp {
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
            bar_row: None,
            user: [None; presets::USER_SLOTS],
            save_dir: std::env::var_os("PORTAMAX_SAVES_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| "saves".into()).join(crate::util::instance::save_key("vocoder")),
            save_next: 0,
            notice: String::new(),
            notice_ticks: 0,
        };
        app.load_user();
        app
    }

    // ---- presets ----

    /// The 13 values of Preset-row entry `idx`: Default, a factory preset or a saved user slot.
    fn preset_values(&self, idx: usize) -> Option<[i32; presets::NV]> {
        match presets::factory(idx) {
            Some(p) => Some(p.v),
            None => self.user.get(idx.checked_sub(presets::FIRST_USER)?).copied().flatten(),
        }
    }

    fn current_values(&self) -> [i32; presets::NV] {
        std::array::from_fn(|i| self.t.get(P_MODE + i))
    }

    fn preset_index(&self) -> usize {
        (self.t.get(P_PRESET).max(0) as usize).min(presets::COUNT - 1)
    }

    /// True when a row was moved after the preset was applied.
    fn preset_edited(&self) -> bool {
        self.preset_values(self.preset_index()).map_or(true, |v| v != self.current_values())
    }

    fn preset_name(&self, idx: usize) -> String {
        match presets::factory(idx) {
            Some(p) => p.name.to_string(),
            None if self.preset_values(idx).is_some() => format!("User {}", idx - presets::FIRST_USER + 1),
            None => "Custom".to_string(),
        }
    }

    /// What the Preset row and the play view show: the name, with a star when a row was changed since.
    fn preset_label(&self) -> String {
        format!("{}{}", self.preset_name(self.preset_index()), if self.preset_edited() { "*" } else { "" })
    }

    fn preset_note(&self) -> String {
        match presets::factory(self.preset_index()) {
            Some(p) => p.note.to_string(),
            None if self.preset_values(self.preset_index()).is_some() => "Your own settings, saved with SAVE.".to_string(),
            None => "Your settings (not a stored preset). SAVE keeps them in a user slot.".to_string(),
        }
    }

    /// The entries the Preset row steps through: Default, the factory presets and the user slots that hold something.
    fn preset_list(&self) -> Vec<usize> {
        (0..presets::COUNT).filter(|i| self.preset_values(*i).is_some()).collect()
    }

    fn step_preset(&mut self, d: i32) {
        let list = self.preset_list();
        let pos = list.iter().position(|i| *i == self.preset_index()).unwrap_or(0) as i32;
        let next = list[(pos + d.signum()).rem_euclid(list.len() as i32) as usize];
        self.apply_preset(next);
    }

    /// Sets all 13 shaping rows from the preset, and the sources only if the preset says so.
    fn apply_preset(&mut self, idx: usize) {
        let Some(v) = self.preset_values(idx) else { return };
        for (i, x) in v.iter().enumerate() {
            self.t.set(P_MODE + i, *x);
        }
        self.t.set(P_PRESET, idx as i32);
        if let Some(p) = presets::factory(idx) {
            if p.modulator == presets::Src::Builtin {
                self.sh.modulator.store(NO_SOURCE, Ordering::Relaxed);
            }
            if p.carrier == presets::Src::Builtin {
                self.sh.carrier.store(NO_SOURCE, Ordering::Relaxed);
            }
        }
    }

    fn say(&mut self, text: String) {
        self.notice = text;
        self.notice_ticks = 150;
    }

    /// SAVE: the current rows into the user slot being edited, else the first empty one, else the oldest.
    fn save_user(&mut self) {
        let cur = self.preset_index();
        let slot = if cur >= presets::FIRST_USER && self.user[cur - presets::FIRST_USER].is_some() {
            cur - presets::FIRST_USER
        } else if let Some(i) = self.user.iter().position(|u| u.is_none()) {
            i
        } else {
            let i = self.save_next % presets::USER_SLOTS;
            self.save_next = i + 1;
            i
        };
        self.user[slot] = Some(self.current_values());
        self.t.set(P_PRESET, (presets::FIRST_USER + slot) as i32);
        let ok = self.write_user();
        self.say(if ok { format!("SAVED AS USER {}", slot + 1) } else { format!("USER {} KEPT FOR THIS SESSION; THE SAVE FILE COULD NOT BE WRITTEN", slot + 1) });
    }

    fn write_user(&self) -> bool {
        let slots: Vec<Option<Vec<i32>>> = self.user.iter().map(|u| u.map(|v| v.to_vec())).collect();
        (|| -> Result<(), Box<dyn std::error::Error>> {
            std::fs::create_dir_all(&self.save_dir)?;
            std::fs::write(self.save_dir.join("user.json"), serde_json::to_vec_pretty(&slots)?)?;
            Ok(())
        })()
        .is_ok()
    }

    fn load_user(&mut self) {
        let Some(slots) = std::fs::read(self.save_dir.join("user.json")).ok().and_then(|b| serde_json::from_slice::<Vec<Option<Vec<i32>>>>(&b).ok()) else { return };
        for (i, s) in slots.into_iter().take(presets::USER_SLOTS).enumerate() {
            self.user[i] = s.filter(|v| v.len() == presets::NV).map(|v| std::array::from_fn(|k| v[k].clamp(DEFS[P_MODE + k].min, DEFS[P_MODE + k].max)));
        }
    }

    fn bands(&self) -> usize {
        BAND_COUNTS[self.t.get(P_BANDS) as usize % BAND_COUNTS.len()]
    }

    fn source_name(&self, carrier: bool) -> String {
        let s = if carrier { &self.sh.carrier } else { &self.sh.modulator }.load(Ordering::Relaxed);
        if s == NO_SOURCE {
            (if carrier { "Built-in synth" } else { "Built-in voice" }).into()
        } else if s == crate::apps::voice_kit::hardware_input(&self.bus) {
            "Mic / line in".into()
        } else {
            self.bus.source_name(s)
        }
    }

    fn show(&self, i: usize) -> String {
        let v = self.t.get(i);
        match i {
            // The name only: the star (changed since) is drawn by the play view and the menu, so that another row moving does not change this one's text.
            P_PRESET => self.preset_name(self.preset_index()),
            P_MODE => MODES[v as usize % 2].into(),
            P_BANDS => BAND_COUNTS[v as usize % 7].to_string(),
            P_FORMANT => format!("{v:+} st"),
            P_RELEASE => format!("{} ms", v * 5),
            P_SIB | P_BREATH | P_WIDTH | P_MIX => format!("{v}%"),
            P_HOLD => (if v == 1 { "On" } else { "Off" }).into(),
            P_WAVE => WAVES[v as usize % 4].into(),
            P_GAIN => format!("+{v} dB"),
            P_LEVEL => format!("{v:+} dB"),
            _ => format!("{v:+} oct"),
        }
    }

    fn edit(&mut self, row: usize, d: i32) {
        match row {
            0 | 1 => self.step_src(row == 1, d),
            2 => self.step_preset(d),
            r if r <= NP + 1 => self.t.nudge(r - 2, d),
            _ => {}
        }
    }

    /// Every source the Modulator or the Carrier row steps through: the built-in one first, then (for the modulator)
    /// the device's mic / line input, then every other app's output.
    fn options(&self, carrier: bool) -> Vec<usize> {
        let mut v = vec![NO_SOURCE];
        let hw = crate::apps::voice_kit::hardware_input(&self.bus);
        if !carrier && hw != NO_SOURCE && hw != self.own {
            v.push(hw);
        }
        let mut s = step_source(&self.bus, NO_SOURCE, 1, &[self.own]);
        while s != NO_SOURCE && v.len() <= self.bus.len() + 2 {
            if !v.contains(&s) {
                v.push(s);
            }
            s = step_source(&self.bus, s, 1, &[self.own]);
        }
        v
    }

    fn step_src(&self, carrier: bool, d: i32) {
        let a = if carrier { &self.sh.carrier } else { &self.sh.modulator };
        let opts = self.options(carrier);
        let i = opts.iter().position(|x| *x == a.load(Ordering::Relaxed)).unwrap_or(0) as i32;
        a.store(opts[(i + d.signum()).rem_euclid(opts.len() as i32) as usize], Ordering::Relaxed);
    }

    /// The panel's touch zones, in its own 784 x 360 units.
    fn zones(&self) -> Vec<(f32, f32, f32, f32, Tap)> {
        vec![
            (16.0, 34.0, 372.0, 38.0, Tap::Source(false)),
            (396.0, 34.0, 372.0, 38.0, Tap::Source(true)),
            (16.0, 76.0, 72.0, 38.0, Tap::PresetPrev),
            (96.0, 76.0, 592.0, 38.0, Tap::PresetNext),
            (696.0, 76.0, 72.0, 38.0, Tap::PresetNext),
            (356.0, 298.0, 112.0, 38.0, Tap::Save),
            (480.0, 298.0, 120.0, 38.0, Tap::Hold),
            (608.0, 298.0, 160.0, 38.0, Tap::Mode),
        ]
    }

    /// The one-line hint under the source buttons: what to do next, from the live state.
    fn hint_line(&self) -> String {
        if self.notice_ticks > 0 {
            return self.notice.clone();
        }
        let ext_mod = self.sh.modulator.load(Ordering::Relaxed) != NO_SOURCE;
        let ext_car = self.sh.carrier.load(Ordering::Relaxed) != NO_SOURCE;
        let held = self.sh.keys.iter().any(|k| k.load(Ordering::Relaxed) > 0);
        if ext_mod && self.sh.in_level.get() < 0.01 {
            format!("NO SIGNAL ON {}: SPEAK OR PLAY INTO IT, OR TAP MODULATOR FOR THE DEMO VOICE", self.source_name(false).to_uppercase())
        } else if !ext_car && !held {
            "HOLD A PAD OR KEY: THE SYNTH CARRIER SPEAKS WITH THE MODULATOR'S VOICE".into()
        } else if !ext_mod {
            "THE DEMO VOICE IS TALKING THROUGH YOUR NOTES. TAP MODULATOR FOR MIC / LINE IN".into()
        } else {
            "THE MODULATOR'S WORDS ARE SHAPING THE CARRIER. LEFT/RIGHT MOVES THE FORMANT".into()
        }
    }

    /// The play view as cells of a 784 x 360 panel, so the shell can draw it in the app's own flavour. Roles ride in
    /// `align` of a rect cell: 10 a band column (its fill opacity is the level), 11 a carrier band marker, 12 a meter
    /// track, 13 the input meter fill, 14 the output meter fill, 15 a button plate, 16 a lit button plate.
    fn frame(&self) -> DawExtra {
        const W: f32 = 784.0;
        const H: f32 = 360.0;
        let ink = Paint { k: 1, rgb: 0, a: 1.0 };
        let dim = Paint { k: 1, rgb: 0, a: 0.8 };
        let accent = Paint { k: 2, rgb: 0, a: 1.0 };
        let mut cells: Vec<DawCell> = Vec::new();
        fn text(cells: &mut Vec<DawCell>, x: f32, y: f32, w: f32, t: String, size: f32, c: Paint, align: u8) {
            cells.push(DawCell { x, y, w, h: size + 8.0, fill: Paint::default(), line: Paint::default(), text: t, ink: c, size, align, radius: 0.0 });
        }
        fn rect(cells: &mut Vec<DawCell>, x: f32, y: f32, w: f32, h: f32, fill: Paint, role: u8) {
            cells.push(DawCell { x, y, w, h, fill, line: Paint::default(), text: String::new(), ink: Paint::default(), size: 0.0, align: role, radius: 2.0 });
        }
        let nb = self.bands();
        text(&mut cells, 16.0, 4.0, 200.0, "VOCODER".into(), 20.0, ink, 0);
        let (lo, hi) = if self.t.get(P_MODE) == 0 { ("140 Hz", "5.5 kHz") } else { ("80 Hz", "12 kHz") };
        text(&mut cells, 220.0, 8.0, 548.0, format!("{}  /  {nb} bands {lo}-{hi}  /  formant {:+}", MODES[self.t.get(P_MODE) as usize % 2], self.t.get(P_FORMANT)), 13.0, dim, 2);
        // The two sources, as buttons: tap to step through demo / mic / other apps.
        for (carrier, x) in [(false, 16.0f32), (true, 396.0)] {
            let external = (if carrier { &self.sh.carrier } else { &self.sh.modulator }).load(Ordering::Relaxed) != NO_SOURCE;
            rect(&mut cells, x, 34.0, 372.0, 38.0, Paint::default(), if external { 16 } else { 15 });
            text(&mut cells, x + 10.0, 36.0, 200.0, (if carrier { "CARRIER  (the sound)" } else { "MODULATOR  (the voice)" }).into(), 11.0, dim, 0);
            text(&mut cells, x + 10.0, 49.0, 300.0, self.source_name(carrier), 15.0, ink, 0);
            text(&mut cells, x + 320.0, 42.0, 44.0, "TAP >".into(), 12.0, dim, 2);
        }
        // The preset strip: PREV, the name (tap to step on), NEXT. A star after the name means a row was changed since.
        rect(&mut cells, 16.0, 76.0, 72.0, 38.0, Paint::default(), 15);
        text(&mut cells, 16.0, 82.0, 72.0, "<".into(), 22.0, ink, 1);
        let edited = self.preset_edited();
        rect(&mut cells, 96.0, 76.0, 592.0, 38.0, Paint::default(), if edited { 16 } else { 15 });
        let list = self.preset_list();
        let pos = list.iter().position(|i| *i == self.preset_index()).map_or(0, |p| p + 1);
        text(&mut cells, 106.0, 76.0, 200.0, format!("PRESET {pos}/{}  (TAP: NEXT)", list.len()), 11.0, dim, 0);
        text(&mut cells, 96.0, 80.0, 592.0, self.preset_label(), 24.0, ink, 1);
        rect(&mut cells, 696.0, 76.0, 72.0, 38.0, Paint::default(), 15);
        text(&mut cells, 696.0, 82.0, 72.0, ">".into(), 22.0, ink, 1);
        text(&mut cells, 16.0, 118.0, 752.0, self.hint_line(), 13.0, ink, 0);
        let (x0, x1, base, top) = (40.0f32, 744.0f32, 288.0f32, 166.0f32);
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
            let y = 304.0 + k as f32 * 24.0;
            text(&mut cells, 16.0, y - 6.0, 44.0, label.into(), 12.0, dim, 0);
            rect(&mut cells, 64.0, y, 280.0, 10.0, Paint::default(), 12);
            rect(&mut cells, 64.0, y, (280.0 * v.clamp(0.0, 1.0)).max(6.0), 10.0, Paint { k: 2, rgb: 0, a: 1.0 }, 13 + k as u8);
        }
        rect(&mut cells, 356.0, 298.0, 112.0, 38.0, Paint::default(), if self.notice_ticks > 0 && self.notice.starts_with("SAVED") { 16 } else { 15 });
        text(&mut cells, 356.0, 306.0, 112.0, "SAVE".into(), 14.0, ink, 1);
        let held = self.t.get(P_HOLD) == 1;
        rect(&mut cells, 480.0, 298.0, 120.0, 38.0, Paint::default(), if held { 16 } else { 15 });
        text(&mut cells, 480.0, 306.0, 120.0, if held { "HOLD ON" } else { "HOLD" }.into(), 14.0, ink, 1);
        rect(&mut cells, 608.0, 298.0, 160.0, 38.0, Paint::default(), 15);
        text(&mut cells, 608.0, 306.0, 160.0, MODES[mode as usize % 2].to_uppercase(), 14.0, ink, 1);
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
        kit::footer(fb, "PADS AND MIDI PLAY THE CARRIER  -  LEFT/RIGHT FORMANT  -  R1 MENU", panel, dim);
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
    /// What audio input `port` listens to now (`None`: no such port; `Some(None)`: nothing).
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        match port { 0 => Some(crate::audio_bus::source_opt(self.sh.modulator.load(Ordering::Relaxed))), 1 => Some(crate::audio_bus::source_opt(self.sh.carrier.load(Ordering::Relaxed))), _ => None }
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
            "HOLD PADS \u{B7} \u{25C0}\u{25B6} FORMANT \u{B7} \u{2191}\u{2193} BANDS \u{B7} TAP A SOURCE \u{B7} R1 MENU".into()
        }
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut rows = vec![("Modulator".to_string(), self.source_name(false), false), ("Carrier".to_string(), self.source_name(true), false)];
        rows.extend((0..NP).map(|i| (DEFS[i].label.to_string(), self.show(i), false)));
        rows
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let t = &self.t;
        let pick = |carrier: bool| {
            let o = self.options(carrier);
            let cur = (if carrier { &self.sh.carrier } else { &self.sh.modulator }).load(Ordering::Relaxed);
            RowShape::choice(o.iter().position(|x| *x == cur).unwrap_or(0), o.len())
        };
        let mut shapes = vec![pick(false), pick(true)];
        let list = self.preset_list();
        shapes.extend((0..NP).map(|i| match i {
            P_PRESET => RowShape::choice(list.iter().position(|x| *x == self.preset_index()).unwrap_or(0), list.len()),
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
            let mut fb = FrameBuffer::new();
            self.draw_menu(&mut fb);
            return kit::screen_extra(&fb);
        }
        SlintExtra::Daw(self.frame())
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.down = false;
            self.bar_row = None;
            return;
        }
        if self.down {
            if let Some(r) = self.bar_row {
                self.set_bar(r, x);
            }
            return;
        }
        self.down = true;
        if self.menu {
            self.menu_tap(x, y);
            return;
        }
        // The play view's buttons: a stray tap on the bands does nothing (it used to freeze the vowel).
        let hit = self.zones().into_iter().rev().find(|z| x >= z.0 && y >= z.1 && x < z.0 + z.2 && y < z.1 + z.3);
        match hit.map(|z| z.4) {
            Some(Tap::Source(carrier)) => self.step_src(carrier, 1),
            Some(Tap::Hold) => self.t.nudge(P_HOLD, 1),
            Some(Tap::Mode) => self.t.nudge(P_MODE, 1),
            Some(Tap::PresetPrev) => self.step_preset(-1),
            Some(Tap::PresetNext) => self.step_preset(1),
            Some(Tap::Save) => self.save_user(),
            None => {}
        }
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
        self.notice_ticks = self.notice_ticks.saturating_sub(1);
        // The carrier synth's keys: MIDI and note-bus keys, and the pads from C3 up.
        for n in 0..128 {
            let pad = (0..16).any(|p| input.grid[p] && 48 + crate::pad_order::rank(p) == n);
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
            if input.knob2_press && self.row == 2 {
                self.apply_preset(0);
            } else if input.knob2_press && self.row > 2 {
                self.t.reset(self.row - 2);
            }
        } else {
            if input.dial2() != 0 {
                self.t.nudge(P_FORMANT, input.dial2().signum());
            }
            if input.navigation_steps != 0 {
                self.t.nudge(P_BANDS, input.navigation_steps.signum());
            }
            if input.dial1() != 0 {
                self.t.nudge(P_SIB, input.dial1().signum());
            }
            // Pressing a knob steps the preset: knob 1 forward, knob 2 back.
            if input.knob1_press {
                self.step_preset(1);
            } else if input.knob2_press {
                self.step_preset(-1);
            }
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.menu {
            self.draw_menu(fb);
        } else {
            self.screen(fb);
        }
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
            agc_env: 0.0,
            agc_gain: 1.0,
            car_agc_env: 0.0,
            car_agc_gain: 1.0,
            lim: 1.0,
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
            let nz = self.hiss.next();
            let p = &mut self.phase[n];
            let w = match wave {
                3 => nz * 1.2,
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
    /// Modulator leveller: peak follower and the gain it asks for (external modulator only).
    agc_env: f32,
    agc_gain: f32,
    /// Carrier leveller for Classic mode (Modern whitens the carrier per band instead).
    car_agc_env: f32,
    car_agc_gain: f32,
    /// Output limiter gain.
    lim: f32,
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
        // A mic or line signal is far quieter than the built-in voice: the Mod gain row lifts it into the bands.
        let mg = if ext_mod { 10f32.powf(self.t.get(P_GAIN) as f32 / 20.0) } else { 1.0 };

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
        // An external modulator is levelled to AGC_TARGET, so the makeup is predictable: speech through a normal carrier lands near -12..-6 dBFS.
        let wet_gain = (if modern { 0.9 } else { 2.6 }) * if ext_mod { MAKEUP } else { 1.0 } * 10f32.powf(t.get(P_LEVEL) as f32 / 20.0);
        let (agc_att, agc_rel, agc_up, agc_down, agc_idle) = (coef_for(0.002, sr), coef_for(0.25, sr), coef_for(0.4, sr), coef_for(0.01, sr), coef_for(1.5, sr));
        let (cag_att, cag_rel, cag_up, cag_down) = (coef_for(0.002, sr), coef_for(0.3, sr), coef_for(0.3, sr), coef_for(0.02, sr));
        let (rise, fall) = (coef_for(0.01, sr), coef_for(0.06, sr));
        let lim_rel = coef_for(LIMIT_RELEASE, sr);
        // On another app's carrier Breath starts above 25% (so the default 10% changes nothing there: Modern whitening would
        // blow a faint noise floor in an empty band up to full level) and then grows with its square.
        let ext_breath = ((breath - 0.25) / 0.75).max(0.0).powi(2) * 0.5;
        if !ext_car {
            let semis_cv = self.pitch_cv.get().clamp(-1.0, 1.0) * crate::modbus::VOCT_SEMITONES_PER_UNIT;
            self.synth.prepare(&self.sh.keys, t.get(P_OCTAVE), semis_cv, sr);
        }
        let (mut in_peak, mut out_peak) = (0.0f32, 0.0f32);
        for n in 0..frames {
            let m = if ext_mod { (mod_buf.get(n).copied().unwrap_or(0.0) * mg).clamp(-4.0, 4.0) } else { self.talker.next(sr) };
            let c = if ext_car { car_buf.get(n).copied().unwrap_or(0.0) } else { self.synth.next(wave, breath, rise, fall) };
            // Breath also roughens another app's carrier (a whisper needs noise a pad or a saw does not have), but only
            // while that carrier sounds, judged on the carrier itself so that the noise cannot hold itself open.
            let c_raw = c;
            let c = if ext_car && ext_breath > 0.0 { c + self.hiss.next() * ext_breath * (self.car_env * 20.0).min(1.0) } else { c };
            in_peak = in_peak.max(m.abs());
            // Modulator leveller: slow, bounded gain so a quiet mic still drives full bands; below the gate the gain
            // eases back to 1, so silence and mic hiss are not amplified.
            let ma = if ext_mod {
                let a = m.abs();
                self.agc_env += (a - self.agc_env) * if a > self.agc_env { agc_att } else { agc_rel };
                let open = self.agc_env > AGC_GATE;
                let want = if open { (AGC_TARGET / self.agc_env).clamp(AGC_MIN, AGC_MAX) } else { 1.0 };
                let coef = if want < self.agc_gain { if open { agc_down } else { agc_idle } } else { agc_up };
                self.agc_gain += (want - self.agc_gain) * coef;
                m * self.agc_gain
            } else {
                m
            };
            // Classic has no per-band whitening, so a quiet carrier is levelled to a fixed peak instead.
            let cf = if ext_car && !modern {
                let a = c.abs();
                self.car_agc_env += (a - self.car_agc_env) * if a > self.car_agc_env { cag_att } else { cag_rel };
                let want = if self.car_agc_env > CAR_GATE { (CAR_TARGET / self.car_agc_env).clamp(0.25, CAR_MAX) } else { 1.0 };
                let coef = if want < self.car_agc_gain { cag_down } else { cag_up };
                self.car_agc_gain += (want - self.car_agc_gain) * coef;
                c * self.car_agc_gain
            } else {
                c
            };
            let pm = if modern { ma - 0.6 * self.prev } else { ma };
            self.prev = ma;
            let (mut wl, mut wr) = (0.0f32, 0.0f32);
            for k in 0..nb {
                let b = self.a2[k].run(self.a1[k].run(pm, &self.ac[k]).1, &self.ac[k]).1;
                if !hold {
                    let r = b.abs() * 1.5708;
                    let coef = if r > self.env[k] { attack } else { self.rel[k] };
                    self.env[k] += (r - self.env[k]) * coef;
                }
                let mut cb = self.c2[k].run(self.c1[k].run(cf, &self.sc[k]).1, &self.sc[k]).1;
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
            let ca = c_raw.abs();
            if ca > self.car_env {
                self.car_env = ca;
            } else {
                self.car_env += (ca - self.car_env) * car_fall;
            }
            let present = (self.car_env * 20.0).min(1.0);
            let noise = self.hp_noise.run(self.hiss.next(), &hpn).2 * self.sib_env * sib * 2.0 * present;
            let dry = (m / mg).clamp(-1.0, 1.0);
            let (wet_l, wet_r) = (wl * wet_gain + noise, wr * wet_gain + noise);
            let want = (LIMIT / wet_l.abs().max(wet_r.abs()).max(1e-6)).min(1.0);
            self.lim = if want < self.lim { want } else { self.lim + (1.0 - self.lim) * lim_rel };
            let l = (dry * (1.0 - mix) + wet_l * self.lim * mix).tanh();
            let r = (dry * (1.0 - mix) + wet_r * self.lim * mix).tanh();
            out_peak = out_peak.max(l.abs() * out_gain).max(r.abs() * out_gain);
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
        // Peak meters with a quick fall, so a syllable is seen and not only the last block.
        self.sh.in_level.set(in_peak.min(1.0).max(self.sh.in_level.get() * 0.6));
        self.sh.out_level.set(out_peak.min(1.0).max(self.sh.out_level.get() * 0.6));
        self.mod_buf = mod_buf;
        self.car_buf = car_buf;
    }
}

// ---- the menu: every row a cell with [-] [+], and a plain-words line about the selected one (frame pixels, 640 x 360) ----

/// What a tap on a play-view button does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tap {
    Source(bool),
    Hold,
    Mode,
    PresetPrev,
    PresetNext,
    Save,
}

const MENU: Pal = Pal {
    bg: Rgb565::new(2, 3, 4),
    plate: Rgb565::new(5, 10, 8),
    plate_hi: Rgb565::new(8, 17, 13),
    edge: Rgb565::new(14, 30, 22),
    ink: Rgb565::new(28, 58, 30),
    dim: Rgb565::new(20, 44, 28),
    accent: Rgb565::new(31, 38, 8),
    lit: Rgb565::new(15, 56, 30),
};

/// The cell of menu row `r`: eight rows down, two columns across.
fn row_rect(r: usize) -> (i32, i32, i32, i32) {
    (12 + (r / 8) as i32 * 314, 38 + (r % 8) as i32 * 34, 302, 32)
}
/// The SAVE button in the menu's title bar.
const SAVE_BTN: (i32, i32, i32, i32) = (528, 3, 100, 32);
/// The [-] and [+] buttons of a row.
fn row_buttons(r: usize) -> [(i32, i32, i32, i32); 2] {
    let (x, y, w, _) = row_rect(r);
    [(x + w - 82, y + 1, 38, 30), (x + w - 42, y + 1, 38, 30)]
}

fn help_for(row: usize) -> &'static str {
    match row {
        0 => "MODULATOR: the voice that does the talking. The demo voice, your mic / line in, or another app.",
        1 => "CARRIER: the sound that gets to speak. The built-in synth (play pads or keys) or another app.",
        2 => "PRESET",
        3 => "MODE: Classic is the buzzy 1970s sound. Modern is wider and clearer for speech.",
        4 => "BANDS: how many slices the voice is cut into. More is clearer, fewer is more robotic.",
        5 => "FORMANT: moves the vowels up or down (chipmunk or giant) without changing the pitch.",
        6 => "RELEASE: how fast a band lets go. Short is crisp and clipped, long is smooth and washy.",
        7 => "SIBILANCE: adds hiss for s and t sounds, which a synth carrier cannot make by itself.",
        8 => "HOLD: freezes the vowel so it keeps droning after the voice stops.",
        9 => "CARRIER WAVE: the built-in synth. Saw is buzzy, pulse is hollow, super saw thick, noise a whisper.",
        10 => "BREATH: noise mixed into the carrier (built-in synth or another app), for airy, whispery speech.",
        11 => "OCTAVE: moves the built-in synth up or down by octaves.",
        12 => "WIDTH: spreads the bands between the left and right speakers.",
        13 => "MIX: 100% is all vocoder, 0% is only the modulator itself.",
        14 => "MOD GAIN: boosts a quiet mic. An auto-leveller evens out soft and loud speech.",
        _ => "LEVEL: output makeup after the vocoder. Raise it if OUT sits low, lower it if it clips.",
    }
}

impl VocoderApp {
    /// Row `r`'s bar runs from the row's left edge (+8) to just before its value and buttons.
    fn set_bar(&mut self, r: usize, x: f32) {
        let (rx, _, rw, _) = row_rect(r);
        let n = crate::touch_range::bar_value(x, (rx + 8) as f32, (rw - 98) as f32);
        if r == 2 {
            // The Preset bar picks from the list of presets that exist.
            let list = self.preset_list();
            let pick = list[((n.clamp(0.0, 1.0) * (list.len() - 1) as f32).round() as usize).min(list.len() - 1)];
            if pick != self.preset_index() || self.preset_edited() {
                self.apply_preset(pick);
            }
            return;
        }
        self.t.set_norm(r - 2, n);
    }

    fn menu_tap(&mut self, x: f32, y: f32) {
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 as f32 && y >= r.1 as f32 && x < (r.0 + r.2) as f32 && y < (r.1 + r.3) as f32;
        if inside(SAVE_BTN) {
            self.save_user();
            return;
        }
        for r in 0..NP + 2 {
            if let Some(d) = row_buttons(r).iter().position(|b| inside(*b)) {
                self.row = r;
                self.edit(r, if d == 0 { -1 } else { 1 });
                return;
            }
            if inside(row_rect(r)) {
                self.row = r;
                // A parameter row is a bar: the lower part of it sets the value where the finger is and a drag follows.
                if r >= 2 && y >= (row_rect(r).1 + 10) as f32 {
                    self.bar_row = Some(r);
                    self.set_bar(r, x);
                }
                return;
            }
        }
    }

    fn draw_menu(&self, f: &mut FrameBuffer) {
        let p = &MENU;
        f.clear(p.bg).ok();
        kit::text(f, "VOCODER", 12, 4, Size2::Large, p.ink, -1);
        kit::text(f, "THE MODULATOR'S VOICE SHAPES THE CARRIER", 512, 14, Size2::Small, p.dim, 1);
        let b = SAVE_BTN;
        mm::cell(f, b.0, b.1, b.2, b.3, 4, p.plate_hi, if self.notice_ticks > 0 { p.accent } else { p.edge });
        kit::text(f, "SAVE", b.0 + b.2 / 2, b.1 + 9, Size2::Medium, p.ink, 0);
        for r in 0..NP + 2 {
            let (x, y, w, h) = row_rect(r);
            let on = r == self.row;
            mm::cell(f, x, y, w, h, 6, if on { p.plate_hi } else { p.plate }, if on { p.accent } else { p.edge });
            let (name, value) = (self.slint_rows()[r].0.to_uppercase(), if r == 2 { self.preset_label() } else { self.slint_rows()[r].1.clone() });
            kit::text(f, &name, x + 8, y + 9, Size2::Medium, if on { p.accent } else { p.ink }, -1);
            kit::text(f, &mm::fit(&value, if r == 2 { 150 } else { 86 }, Size2::Small), x + w - 88, y + 11, Size2::Small, p.ink, 1);
            if r >= 2 {
                // The row's bar: a track and the fill up to the value.
                let (tw, ty) = (w - 98, y + h - 6);
                kit::round_rect(f, x + 8, ty, tw, 3, 1, p.edge);
                let fill = (tw as f32 * self.t.norm(r - 2).clamp(0.0, 1.0)) as i32;
                if fill > 0 { kit::round_rect(f, x + 8, ty, fill, 3, 1, p.accent); }
            }
            for (i, (bx, by, bw, bh)) in row_buttons(r).into_iter().enumerate() {
                mm::cell(f, bx, by, bw, bh, 4, p.plate_hi, p.edge);
                kit::text(f, if i == 0 { "-" } else { "+" }, bx + bw / 2, by + 7, Size2::Medium, p.ink, 0);
            }
        }
        let help = if self.notice_ticks > 0 { self.notice.clone() } else if self.row == 2 { format!("PRESET: {} Tap SAVE to keep the current rows as a user preset.", self.preset_note()) } else { help_for(self.row.min(NP + 1)).to_string() };
        kit::text(f, &mm::fit(&help, 616, Size2::Small), 12, 314, Size2::Small, p.ink, -1);
        kit::text(f, "UP/DOWN: ROW   LEFT/RIGHT: VALUE   L1+SELECT: RESET   TAP - OR + TO CHANGE   R1: VOCODER", 12, 332, Size2::Small, p.dim, -1);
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
        for wave in 0..4 {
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
        assert!(matches!(r.app.slint_extra(), SlintExtra::Screen(_)), "the menu is a picture with its own touch zones");
        r.app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(matches!(r.app.slint_extra(), SlintExtra::Daw(_)));
        r.app.slint_pointer_pick(300.0, 200.0);
        r.app.slint_pointer_pick(-1.0, -1.0);
        assert_eq!(r.app.t.get(P_HOLD), 0, "a stray tap on the bands no longer freezes the vowel");
        r.app.slint_pointer_pick(540.0, 317.0);
        r.app.slint_pointer_pick(-1.0, -1.0);
        assert_eq!(r.app.t.get(P_HOLD), 1, "the HOLD button holds");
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

    /// Mean square of `x` in windows of `win` samples.
    fn windows(x: &[f32], win: usize) -> Vec<f32> {
        x.chunks_exact(win).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / win as f32).sqrt()).collect()
    }

    fn correlation(a: &[f32], b: &[f32]) -> f32 {
        let n = a.len().min(b.len()) as f32;
        let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
        let (mut num, mut da, mut db) = (0.0, 0.0, 0.0);
        for (x, y) in a.iter().zip(b) {
            num += (x - ma) * (y - mb);
            da += (x - ma).powi(2);
            db += (y - mb).powi(2);
        }
        num / (da * db).sqrt().max(1e-12)
    }

    /// The point of a vocoder: the modulator's loudness over time is imposed on the carrier, band by band. A 1 kHz tone
    /// that swells and fades twice a second must make the carrier swell and fade with it, in both modes, with the
    /// built-in synth (a held key) and with another app's output as the carrier.
    #[test]
    fn the_modulator_imposes_its_envelope_on_the_carrier_and_the_output_tracks_it() {
        let env = |i: f32| 0.5 * (1.0 + (TAU * 2.0 * i / SR - 1.5708).sin());
        let tone = move |i: f32| 0.5 * env(i) * (TAU * 1000.0 * i / SR).sin();
        for mode in [0, 1] {
            for external_carrier in [false, true] {
                let mut r = rig();
                r.app.t.set(P_MODE, mode);
                r.app.t.set(P_WAVE, 0);
                r.app.t.set(P_BREATH, 0);
                r.app.t.set(P_SIB, 0);
                r.app.t.set(P_RELEASE, 3);
                r.use_sources(true, external_carrier);
                if !external_carrier {
                    r.key(48, true);
                }
                // Four seconds; the first one lets the filters and followers settle.
                let out = r.run(375, &tone, &|i| 0.4 * (TAU * 220.0 * i / SR).sin() + 0.3 * (TAU * 1100.0 * i / SR).sin());
                let (m_all, o_all): (Vec<f32>, Vec<f32>) = ((0..out.len()).map(|i| tone(i as f32)).collect(), out.clone());
                let skip = 48_000;
                let win = 960; // 20 ms
                let m_env = windows(&m_all[skip..], win);
                let o_env = windows(&o_all[skip..], win);
                let level = rms(&out[skip..]);
                assert!(level > 0.02, "mode {mode} external carrier {external_carrier}: the output is not silent ({level})");
                let c = correlation(&m_env, &o_env);
                assert!(c > 0.9, "mode {mode} external carrier {external_carrier}: output envelope follows the modulator, correlation {c}");
                let (lo, hi) = (o_env.iter().cloned().fold(f32::MAX, f32::min), o_env.iter().cloned().fold(0.0, f32::max));
                assert!(hi > lo * 5.0, "mode {mode} external carrier {external_carrier}: it swells and fades ({lo} .. {hi})");
            }
        }
    }

    #[test]
    fn mod_gain_lifts_a_quiet_mic_into_the_bands_but_leaves_the_built_in_voice_alone() {
        let quiet = |i: f32| 0.01 * (TAU * 1000.0 * i / SR).sin();
        let level = |gain: i32| {
            let mut r = rig();
            r.app.t.set(P_GAIN, gain);
            r.app.t.set(P_WAVE, 0);
            r.use_sources(true, false);
            r.key(48, true);
            let out = r.run(80, &quiet, &|_| 0.0);
            rms(&out[out.len() / 2..])
        };
        let (flat, lifted) = (level(0), level(36));
        assert!(lifted > flat * 8.0, "+36 dB lifts a -40 dB mic: {flat} -> {lifted}");
        assert!(lifted > 0.02, "a quiet mic is audible once lifted: {lifted}");
        // The built-in voice is not touched by the gain.
        let voice = |gain: i32| {
            let mut r = rig();
            r.app.t.set(P_GAIN, gain);
            r.key(48, true);
            let o = r.talk(100);
            rms(&o[o.len() / 2..])
        };
        assert!((voice(0) - voice(36)).abs() < 1e-4);
        // The IN meter shows the lifted level.
        let mut r = rig();
        r.use_sources(true, false);
        r.run(20, &quiet, &|_| 0.0);
        assert!((r.app.sh.in_level.get() - 0.0398).abs() < 0.004, "the default +12 dB turns 0.01 into 0.04: {}", r.app.sh.in_level.get());
    }

    #[test]
    fn the_modulator_row_offers_the_demo_voice_then_mic_line_in_then_other_apps() {
        let mut r = rig();
        let hw = r.bus.register("Hardware input");
        drop(hw);
        let hw = r.bus.index_of("Hardware input").unwrap();
        let o = r.app.options(false);
        assert_eq!(o[0], NO_SOURCE);
        assert_eq!(o[1], hw, "the mic / line input comes right after the demo voice");
        assert!(o.len() >= 4 && !o.contains(&r.app.own));
        r.app.edit(0, 1);
        assert_eq!(r.app.source_name(false), "Mic / line in");
        r.app.edit(0, -1);
        assert_eq!(r.app.source_name(false), "Built-in voice");
        assert_eq!(r.app.source_name(true), "Built-in synth");
        assert_eq!(r.app.slint_row_shapes().len(), r.app.slint_rows().len());
        assert_eq!(r.app.slint_rows().len(), NP + 2);
    }

    #[test]
    fn the_play_view_says_what_to_do_and_has_buttons_and_band_meters() {
        let mut r = rig();
        assert!(r.app.hint_line().starts_with("HOLD A PAD OR KEY"), "{}", r.app.hint_line());
        r.key(48, true);
        r.talk(10);
        assert!(r.app.hint_line().contains("DEMO VOICE"), "{}", r.app.hint_line());
        r.use_sources(true, false);
        r.run(10, &|_| 0.0, &|_| 0.0);
        assert!(r.app.hint_line().starts_with("NO SIGNAL ON"), "{}", r.app.hint_line());
        r.run(20, &|i| 0.3 * (TAU * 500.0 * i / SR).sin(), &|_| 0.0);
        assert!(r.app.hint_line().contains("SHAPING"), "{}", r.app.hint_line());
        let f = r.app.frame();
        let nb = r.app.bands();
        assert_eq!(f.cells.iter().filter(|c| c.text.is_empty() && c.align == 10).count(), nb, "one meter column per band");
        for role in [12u8, 13, 14] {
            assert!(f.cells.iter().any(|c| c.text.is_empty() && c.align == role), "role {role}");
        }
        assert!(f.cells.iter().any(|c| c.text.contains("MODULATOR")) && f.cells.iter().any(|c| c.text.contains("CARRIER")));
        for z in r.app.zones() {
            assert!(z.2 >= 36.0 && z.3 >= 36.0, "{z:?} is a touch target");
        }
        // Tapping the source buttons steps them; the mode button flips Classic / Modern.
        let m0 = r.app.sh.modulator.load(Ordering::Relaxed);
        r.app.slint_pointer_pick(0.0 + 100.0, 50.0);
        r.app.slint_pointer_pick(-1.0, -1.0);
        assert_ne!(r.app.sh.modulator.load(Ordering::Relaxed), m0);
        r.app.slint_pointer_pick(680.0, 317.0);
        r.app.slint_pointer_pick(-1.0, -1.0);
        assert_eq!(r.app.t.get(P_MODE), 0);
    }

    #[test]
    fn the_menu_explains_every_row_reads_at_4_5_to_1_and_its_buttons_work() {
        for (name, fg, bg) in MENU.text_pairs() {
            assert!(mm::contrast(fg, bg) >= 4.5, "{name}");
        }
        for row in 0..NP + 2 {
            let h = help_for(row);
            assert!(!h.is_empty() && h.chars().count() <= 102, "row {row}: {h}");
            let (x, y, w, hh) = row_rect(row);
            assert!(x >= 0 && y >= 0 && x + w <= 640 && y + hh <= 360);
            for b in row_buttons(row) {
                assert!(b.2 >= 29 && b.3 >= 29, "row {row} button {b:?}");
            }
        }
        let mut r = rig();
        r.app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        let mut fb = FrameBuffer::new();
        r.app.draw(&mut fb);
        let first = fb.buffer().to_vec();
        assert!(first.iter().filter(|p| **p != first[0]).count() > 8000);
        let tap = |r: &mut Rig, b: (i32, i32, i32, i32)| {
            r.app.slint_pointer_pick((b.0 + b.2 / 2) as f32, (b.1 + b.3 / 2) as f32);
            r.app.slint_pointer_pick(-1.0, -1.0);
        };
        let before = r.app.t.get(P_FORMANT);
        tap(&mut r, row_buttons(P_FORMANT + 2)[1]);
        assert_eq!((r.app.row, r.app.t.get(P_FORMANT)), (P_FORMANT + 2, before + 1));
        tap(&mut r, row_buttons(P_FORMANT + 2)[0]);
        tap(&mut r, row_buttons(P_FORMANT + 2)[0]);
        assert_eq!(r.app.t.get(P_FORMANT), before - 1);
        let g = r.app.t.get(P_GAIN);
        tap(&mut r, row_buttons(P_GAIN + 2)[1]);
        assert_eq!(r.app.t.get(P_GAIN), g + 3);
        tap(&mut r, row_rect(7));
        assert_eq!(r.app.row, 7);
        let mut fb2 = FrameBuffer::new();
        r.app.draw(&mut fb2);
        assert_ne!(first, fb2.buffer().to_vec(), "the selection and values are drawn");
    }

    /// Speech-like mic signal: a 120 Hz buzz through three vowel formants, syllables at 4 Hz, peaking at `peak`.
    fn speech(peak: f32) -> impl Fn(f32) -> f32 {
        move |i: f32| {
            let t = i / SR;
            let syl = (0.5 - 0.5 * (TAU * 4.0 * t).cos()).powf(1.5);
            let phrase = if (t % 1.2) < 0.9 { 1.0 } else { 0.0 };
            let v: f32 = (1..=24).map(|h| {
                let f = 120.0 * h as f32;
                let g = (-((f - 600.0) / 250.0).powi(2)).exp() + 0.6 * (-((f - 1500.0) / 400.0).powi(2)).exp() + 0.3 * (-((f - 2600.0) / 500.0).powi(2)).exp();
                g * (TAU * f * t).sin()
            }).sum();
            peak * 0.2 * v * syl * phrase
        }
    }

    /// A Plaits-like carrier: harmonic-rich saw at about 110 Hz, peaking at `peak` (Plaits' real output sits around 0.1 to 0.3).
    fn plaits_like(peak: f32) -> impl Fn(f32) -> f32 {
        move |i: f32| peak * (2.0 * ((i * 110.0 / SR) % 1.0) - 1.0)
    }

    fn peak_of(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |a, v| a.max(v.abs()))
    }

    #[test]
    fn quiet_speech_through_a_plaits_level_carrier_comes_out_loud_in_both_modes() {
        for mode in [0, 1] {
            let mut r = rig();
            r.app.t.set(P_MODE, mode);
            r.use_sources(true, true);
            let (mut out, mut meter) = (Vec::new(), 0.0f32);
            for _ in 0..240 {
                out.extend(r.run(1, &speech(0.05), &plaits_like(0.15)));
                meter = meter.max(r.app.sh.out_level.get());
            }
            let tail = &out[out.len() / 2..];
            eprintln!("vocoder mode {mode}: OUT peak {} (meter {meter})", peak_of(tail));
            assert!(peak_of(tail) >= 0.25, "mode {mode}: OUT peak {}", peak_of(tail));
            assert!(peak_of(tail) < 1.0001, "mode {mode}: the limiter holds");
            assert!(meter >= 0.2, "mode {mode}: the OUT meter follows the output while speaking: {meter}");
            // No modulator: silent. No carrier: silent.
            let quiet = r.run(200, &|_| 0.0, &plaits_like(0.15));
            assert!(rms(&quiet[quiet.len() - 4096..]) < 0.002, "mode {mode}: silent without a modulator");
            let mut r = rig();
            r.app.t.set(P_MODE, mode);
            r.use_sources(true, true);
            let out = r.run(240, &speech(0.05), &|_| 0.0);
            assert!(peak_of(&out) < 0.002, "mode {mode}: silent without a carrier: {}", peak_of(&out));
        }
    }

    #[test]
    fn mic_hiss_is_not_levelled_up_into_the_bands() {
        for mode in [0, 1] {
            let mut r = rig();
            r.app.t.set(P_MODE, mode);
            r.app.t.set(P_SIB, 0);
            r.use_sources(true, true);
            let seed = std::cell::Cell::new(12345u32);
            let hiss = move |_: f32| {
                seed.set(seed.get().wrapping_mul(1664525).wrapping_add(1013904223));
                ((seed.get() >> 8) as f32 / 8_388_608.0 - 1.0) * 0.0008
            };
            let out = r.run(200, &hiss, &plaits_like(0.15));
            assert!(peak_of(&out[out.len() / 2..]) < 0.05, "mode {mode}: {}", peak_of(&out[out.len() / 2..]));
        }
    }

    #[test]
    fn the_level_row_is_output_makeup_and_mod_gain_reaches_48_db() {
        let at = |lvl: i32| {
            let mut r = rig();
            r.app.t.set(P_LEVEL, lvl);
            r.use_sources(true, true);
            let out = r.run(240, &speech(0.05), &plaits_like(0.15));
            rms(&out[out.len() / 2..])
        };
        assert!(at(6) > at(-6) * 1.5, "{} {}", at(-6), at(6));
        assert_eq!(DEFS[P_GAIN].max, 48);
        assert_eq!(DEFS[P_LEVEL].default, 0);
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
#[cfg(test)]
#[path = "vocoder/sheet_tests.rs"]
mod sheet_tests;
