//! Dexed: a DX7-compatible six-operator FM synth you can see and edit with a finger. The sound is Dexed's own engine
//! (vendor/dexed/msfa, Apache-2.0, (c) Pascal Gauthier and Google) through vendor/bridge/dexed_bridge.cc: the DX7's
//! integer envelopes, rate and level scaling, keyboard scaling, LFO, pitch envelope, operator feedback and all 32
//! algorithms. Everything the DX7's front panel could reach is on the touch screen (`ui.rs`), on one side-scrolling
//! canvas of five panels (`ui_kit::pan`, `docs/WIDE_CANVAS.md`): the platter, the slider along the bottom, a finger on
//! the background or the D-pad pan it, and the shell paints only the 800 x 432 window (`paint_window`).
//!
//! * OPERATORS: all six at once: on, output level, mode, coarse, fine, detune and a small envelope each.
//! * ENVELOPES: one envelope big (an operator's or the pitch EG, the handles drag), its eight values, and the
//!   operator's velocity, amp mod, rate scaling, break point, depths and curves.
//! * ALGORITHM: all 32 algorithms drawn from the engine's own wiring table (`algo.rs`), operators tappable, feedback,
//!   key sync, transpose, and the operators' levels beside the real output waveform.
//! * LFO + PEG: the LFO and the pitch envelope.
//! * VOICE: the five macros, the operator switches, the level, and the bank browser (a sheet over this panel:
//!   32-voice banks, search, favourites, STORE and RECALL, EXPORT and IMPORT of `.syx` files).
//!
//! The header holds the voice (opens the bank), A/B (compare the edit against the stored voice), STORE and HEAR.
//!
//! The pads play chromatically from C3, sixteen voices deep. Bend is a pitch wheel (two semitones); Mod is the mod
//! wheel, which the engine routes to the voice's own LFO depth; Pressure is channel aftertouch. The five macros
//! (Bright, Bite, Attack, Tail, Motion) are on the encoders and the Controls pads, and a hand can sweep Bright.
//!
//! Voices: three banks of original ROVE voices are in `dx7_presets/` (written by `tools/make_dx7_bank.py`), and any
//! other `.syx` bank you drop there or in `saves/dexed/inbox` is read too. Only Dexed's "Modern" engine is used; its
//! Mark I and OPL engines are GPL.

pub mod algo;
mod files;
pub mod ui;
pub mod voice;

#[cfg(test)]
mod tests;

use super::mi_kit::{pad_note, Keys, NoteEvent};
use crate::{
    app::play_kit::{self as kit, KitConfig, Layer, PlayHost, PlayKit, Routes},
    app::{App, Input},
    audio::AudioProcessor,
    audio_bus::AudioBus,
    display::FrameBuffer,
    mixer_bus::MixerBus,
    modbus::ModBus,
    paramlist::ParamList,
    spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12},
    util::AtomicF32,
};
use embedded_graphics::{mono_font::MonoTextStyle, pixelcolor::Rgb565, prelude::*, primitives::{PrimitiveStyle, Rectangle}, text::Text};
use std::ffi::{c_double, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU8, AtomicUsize, Ordering},
    Arc, Mutex,
};
use ui::{Act, Kb, Tgt};
use voice::*;

const APP_NAME: &str = "Dexed";

/// Where banks live, anchored at the crate root like `samples/`.
const DX7_PRESETS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/dx7_presets");

// Own palette for the framebuffer drawing: the DX7's green-black glass and amber legends.
const BG: Rgb565 = Rgb565::new(1, 4, 3);
const INK: Rgb565 = Rgb565::new(24, 56, 18);
const ACCENT: Rgb565 = Rgb565::new(31, 42, 4);
const DIM: Rgb565 = Rgb565::new(9, 26, 11);
const FAINT: Rgb565 = Rgb565::new(3, 9, 6);

unsafe extern "C" {
    fn dexed_create(rate: c_double) -> *mut c_void;
    fn dexed_destroy(h: *mut c_void);
    fn dexed_set_rate(h: *mut c_void, rate: c_double);
    fn dexed_load_unpacked_voice(h: *mut c_void, unpacked: *const u8);
    fn dexed_edit_voice(h: *mut c_void, unpacked: *const u8);
    fn dexed_set_op_mask(h: *mut c_void, mask: c_int);
    fn dexed_note_on(h: *mut c_void, midi: c_int, velocity: c_int);
    fn dexed_note_off(h: *mut c_void, midi: c_int);
    fn dexed_sustain(h: *mut c_void, on: c_int);
    fn dexed_all_off(h: *mut c_void);
    fn dexed_controllers(h: *mut c_void, pitch_bend: c_int, mod_wheel: c_int, breath: c_int, foot: c_int, aftertouch: c_int, bend_range: c_int);
    fn dexed_render(h: *mut c_void, out: *mut f32, n: c_int);
    fn dexed_active_voices(h: *mut c_void) -> c_int;
}

pub struct Bank {
    pub name: String,
    pub voices: Vec<Dx7Voice>,
    /// The player's own bank ("My Voices"): always last, always there, stored by STORE.
    pub user: bool,
}

pub const USER_BANK: &str = "My Voices";

/// What a finger on the slide is holding.
#[derive(Clone, Copy, Debug)]
enum Drag {
    /// A pipe: relative to where the finger came down.
    Col { tgt: Tgt, y0: f32, v0: f32 },
    /// One of HOME's four macros: sideways.
    Macro { tgt: Tgt, x0: f32, v0: f32 },
    /// The spectrum on HOME: a note under the finger.
    Hero { zone: usize },
    /// A handle of an envelope (point 1 to 4).
    Env { peg: bool, op: usize, pt: usize },
}

fn is_syx(path: &Path) -> bool {
    path.is_file() && path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("syx"))
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_ascii_lowercase()));
    v
}

/// `dir/*.syx` and each subfolder's `*.syx` as a named bank; loose files at the top form "(root)". Empty banks are
/// dropped.
fn scan_banks(dir: &Path) -> Vec<Bank> {
    let load = |files: Vec<PathBuf>| -> Vec<Dx7Voice> { files.iter().filter(|p| is_syx(p)).filter_map(|p| std::fs::read(p).ok()).flat_map(|d| parse_syx(&d)).collect() };
    let entries = sorted_entries(dir);
    let mut banks = Vec::new();
    let root = load(entries.clone());
    if !root.is_empty() {
        banks.push(Bank { name: "(root)".into(), voices: root, user: false });
    }
    for e in entries.iter().filter(|p| p.is_dir()) {
        let voices = load(sorted_entries(e));
        if !voices.is_empty() {
            banks.push(Bank { name: e.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), voices, user: false });
        }
    }
    banks
}

/// The inbox: each `.syx` file is a bank of its own, named after the file.
fn scan_inbox(dir: &Path) -> Vec<Bank> {
    sorted_entries(dir)
        .into_iter()
        .filter(|p| is_syx(p))
        .filter_map(|p| {
            let voices = parse_syx(&std::fs::read(&p).ok()?);
            let stem = p.file_stem()?.to_string_lossy().into_owned();
            (!voices.is_empty()).then(|| Bank { name: format!("In: {stem}"), voices, user: false })
        })
        .collect()
}

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "dexed",
        layers: vec![Layer::Native(0, "KEYS"), Layer::Controls, Layer::Moments],
        hero: vec![[C_BRIGHT, C_BITE], [C_ATTACK, C_TAIL], [C_MOTION, C_LEVEL], [C_BEND, C_MOD]],
        browse: Some(C_VOICE),
        // The stick is the pitch wheel and the mod wheel; one hand swells pressure, the other sweeps Bright.
        routes: Routes { stick_x: Some(C_BEND), stick_y: Some(C_MOD), hand_l: Some(C_PRESSURE), hand_r: Some(C_BRIGHT) },
        throws: Vec::new(),
        midi_to_pads: false,
        own_expression: false,
    }
}

const C_VOICE: usize = 0;
const C_BANK: usize = 1;
const C_LEVEL: usize = 2;
const C_BEND: usize = 3;
const C_MOD: usize = 4;
const C_PRESSURE: usize = 5;
const C_OCTAVE: usize = 6;
const C_SUSTAIN: usize = 7;
const C_BRIGHT: usize = 8;
const C_BITE: usize = 9;
const C_ATTACK: usize = 10;
const C_TAIL: usize = 11;
const C_MOTION: usize = 12;
const N_CONTROLS: usize = 13;
// Controls only the slide has (not kit controls): the bend range, the touch velocity, the grid layer and the pad lock.
const C_BENDRANGE: usize = 13;
const C_TOUCH: usize = 14;
const C_LAYER: usize = 15;
const C_LOCK: usize = 16;
const N_K: usize = 17;

/// The chord HEAR plays (C3, E3, G3) and for how long.
const HEAR_NOTES: [i32; 3] = [48, 52, 55];
const HEAR_SECONDS: f32 = 1.1;

/// What the UI hands the audio thread.
struct Pending {
    voice: [u8; VCED],
    /// A new voice (cuts the old one's notes, as a program change does) or an edit (sounding notes follow it).
    reset: bool,
}

struct Shared {
    level: AtomicF32,
    /// -1..1, two semitones each way.
    bend: AtomicF32,
    modwheel: AtomicF32,
    pressure: AtomicF32,
    octave: AtomicI32,
    sustain: AtomicBool,
    cv: [Arc<AtomicF32>; 3],
    /// V/Oct, Trig and Level jacks (see `modbus::ModuleJacks`); the audio thread clones it.
    jacks: crate::modbus::ModuleJacks,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    output: Arc<Mutex<Vec<f32>>>,
    peak: AtomicF32,
    voices: AtomicUsize,
    rate: AtomicF32,
    /// A voice waiting for the audio thread.
    pending: Mutex<Option<Pending>>,
    /// Operator switches, bit k for operator k + 1.
    op_mask: AtomicU8,
    /// Counts HEAR taps; the audio thread plays the chord when it changes.
    hear: AtomicU32,
    /// The pitch wheel's range in semitones (1 to 12).
    bend_range: AtomicI32,
    /// The velocity of a note played from the screen, 0 to 1.
    touch: AtomicF32,
}

pub struct DexedApp {
    /// The theme: dark or light (the player's choice, else the system's).
    dark: bool,
    /// Pad lock: a note played from the screen stays down until it is tapped again.
    lock: bool,
    latched: Vec<usize>,
    /// The platter's last angle while a hand is on it, and the part of a step it has turned so far.
    last_angle: Option<f64>,
    acc: f64,
    rng: u64,
    p: Arc<Shared>,
    list: ParamList,
    nav: Arc<AtomicF32>,
    sensitivity: Arc<AtomicF32>,
    taken: bool,
    kit: PlayKit,
    keys: Keys,
    pub banks: Vec<Bank>,
    /// Where the edit buffer was loaded from.
    pub bank: usize,
    pub voice: usize,
    /// The voice being edited, and the stored voice it came from (what A/B compares against).
    pub edit: Dx7Voice,
    pub origin: Dx7Voice,
    pub compare: bool,
    pub macros: Macros,
    pub op_on: [bool; 6],
    pub ui: ui::State,
    drag: Option<Drag>,
    down: bool,
    favs: Vec<(String, String)>,
    dir: PathBuf,
    presets: PathBuf,
    status: String,
    status_age: u32,
    heard: bool,
    /// Something changed that is worth keeping when the app is left.
    touched: bool,
    user_dirty: bool,
    /// The pan settings (turns per panel, direction, momentum, detents).
    pan: crate::ui_kit::pan::PanSettings,
    /// A panel the app wants in view (returned once by `focus_panel`).
    focus: Option<usize>,
    /// A D-pad hop (-1, +1) the dial under it had no use for (returned once by `take_panel_hop`).
    hop: i32,
    /// The panel the rest picture (launcher, pictures, `slint_extra`) shows.
    at: usize,
    /// The view offset latched when the finger came down.
    view: f32,
}

impl DexedApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav: Arc<AtomicF32>, mods: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>) -> Self {
        let dir = files::dir_for(&crate::util::instance::save_key("dexed"));
        Self::with_dirs(Path::new(DX7_PRESETS_DIR), &dir, sensitivity, nav, mods, bus, mixer)
    }

    /// Banks from `presets`, the player's files in `dir` (nothing is written there until the player stores,
    /// exports or edits something and leaves).
    pub fn with_dirs(presets: &Path, dir: &Path, sensitivity: Arc<AtomicF32>, nav: Arc<AtomicF32>, mods: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>) -> Self {
        let output = bus.register(APP_NAME);
        let (mix_level, ext_mix_level) = mixer.register(APP_NAME, &mods);
        let mut app = Self {
            p: Arc::new(Shared {
                level: AtomicF32::new(0.8),
                bend: AtomicF32::new(0.0),
                modwheel: AtomicF32::new(0.0),
                pressure: AtomicF32::new(0.0),
                octave: AtomicI32::new(0),
                sustain: AtomicBool::new(false),
                jacks: crate::modbus::ModuleJacks::register(&mods, APP_NAME, crate::modbus::jack::ALL),
                cv: [mods.register(format!("{APP_NAME}: Bend")), mods.register(format!("{APP_NAME}: Mod")), mods.register(format!("{APP_NAME}: Pressure"))],
                mix_level,
                ext_mix_level,
                output,
                peak: AtomicF32::new(0.0),
                voices: AtomicUsize::new(0),
                rate: AtomicF32::new(48_000.0),
                pending: Mutex::new(None),
                op_mask: AtomicU8::new(0x3F),
                hear: AtomicU32::new(0),
                bend_range: AtomicI32::new(2),
                touch: AtomicF32::new(0.72),
            }),
            list: ParamList::new(),
            nav,
            sensitivity,
            taken: false,
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            keys: Keys::default(),
            banks: Vec::new(),
            bank: 0,
            voice: 0,
            edit: Dx7Voice::init(),
            origin: Dx7Voice::init(),
            compare: false,
            macros: Macros::default(),
            op_on: [true; 6],
            ui: ui::State::default(),
            drag: None,
            dark: false,
            lock: false,
            latched: Vec::new(),
            last_angle: None,
            acc: 0.0,
            rng: 0x2545_F491_4F6C_DD1D,
            down: false,
            favs: files::load_favs(dir),
            dir: dir.to_path_buf(),
            presets: presets.to_path_buf(),
            status: String::new(),
            status_age: 0,
            heard: false,
            touched: false,
            user_dirty: false,
            pan: crate::ui_kit::pan::PanSettings::default(),
            focus: None,
            hop: 0,
            at: 0,
            view: 0.0,
        };
        app.rescan();
        // Where the player left off, else the first voice of the first bank.
        match files::load_edit(dir) {
            Some((edit, at)) => {
                let at = at.and_then(|(name, idx)| app.banks.iter().position(|b| b.name == name && idx < b.voices.len()).map(|b| (b, idx)));
                app.edit = edit;
                app.origin = at.map_or(edit, |(b, v)| app.banks[b].voices[v]);
                if let Some((b, v)) = at {
                    app.bank = b;
                    app.voice = v;
                    app.ui.browse_bank = b;
                }
            }
            None => {
                if let Some(b) = app.banks.iter().position(|b| !b.voices.is_empty()) {
                    app.load_at(b, 0);
                }
            }
        }
        app.touched = false;
        app.dark = files::load_theme(dir).unwrap_or_else(|| !cfg!(test) && files::system_dark());
        app.send(true);
        app
    }

    // ------------------------------------------------------------------------------------------ banks

    /// Reads the preset folders and the inbox again and puts the player's own bank last. Returns the banks and
    /// voices the inbox holds.
    fn rescan(&mut self) -> (usize, usize) {
        let keep = self.banks.get(self.bank).map(|b| b.name.clone());
        let user = match self.banks.iter().position(|b| b.user) {
            Some(i) => self.banks.remove(i).voices,
            None => files::load_user_bank(&self.dir),
        };
        let mut banks = scan_banks(&self.presets);
        banks.extend(scan_inbox(&files::inbox_dir(&self.dir)));
        let inbox: Vec<&Bank> = banks.iter().filter(|b| b.name.starts_with("In: ")).collect();
        let counts = (inbox.len(), inbox.iter().map(|b| b.voices.len()).sum());
        banks.push(Bank { name: USER_BANK.into(), voices: user, user: true });
        self.banks = banks;
        if let Some(i) = keep.and_then(|n| self.banks.iter().position(|b| b.name == n)) {
            self.bank = i;
        }
        self.bank = self.bank.min(self.banks.len() - 1);
        self.ui.browse_bank = self.ui.browse_bank.min(self.banks.len() - 1);
        counts
    }

    fn user_bank(&self) -> usize {
        self.banks.iter().position(|b| b.user).unwrap_or(self.banks.len() - 1)
    }

    fn voices_in_bank(&self) -> usize {
        self.banks.get(self.bank).map_or(0, |b| b.voices.len())
    }

    fn bank_name(&self) -> String {
        self.banks.get(self.bank).map_or_else(|| "(none)".to_string(), |b| b.name.clone())
    }

    pub fn voice_name(&self) -> String {
        self.edit.name()
    }

    pub fn dirty(&self) -> bool {
        self.edit != self.origin
    }

    /// Makes voice `v` of bank `b` the edit buffer (an edit not stored is gone, as on the DX7).
    pub fn load_at(&mut self, b: usize, v: usize) -> bool {
        let Some(voice) = self.banks.get(b).and_then(|bk| bk.voices.get(v)).copied() else { return false };
        self.bank = b;
        self.voice = v;
        self.edit = voice;
        self.origin = voice;
        self.compare = false;
        self.ui.browse_bank = b;
        self.touched = true;
        self.send(true);
        true
    }

    pub fn step_voice(&mut self, d: i32) {
        let n = self.voices_in_bank() as i32;
        if n == 0 {
            self.say("THIS BANK IS EMPTY");
        } else if d != 0 {
            let v = (self.voice as i32 + d.signum()).rem_euclid(n) as usize;
            self.load_at(self.bank, v);
        }
    }

    fn step_bank(&mut self, d: i32) {
        let n = self.banks.len() as i32;
        for k in 1..=n {
            let b = (self.bank as i32 + d.signum() * k).rem_euclid(n) as usize;
            if !self.banks[b].voices.is_empty() {
                if b != self.bank {
                    self.load_at(b, 0);
                }
                return;
            }
        }
    }

    // ------------------------------------------------------------------------------------------ the sound

    /// What the engine plays: the edit buffer (or the stored voice while comparing) with the macros on top.
    fn sounding_voice(&self) -> Dx7Voice {
        self.macros.apply(&self.shown())
    }

    /// The voice the screen shows: the edit buffer, or the stored voice while comparing.
    fn shown(&self) -> Dx7Voice {
        if self.compare {
            self.origin
        } else {
            self.edit
        }
    }

    fn op_mask(&self) -> u8 {
        (0..6).fold(0u8, |m, k| m | (self.op_on[k] as u8) << k)
    }

    /// Queues the sounding voice for the audio thread.
    fn send(&self, reset: bool) {
        let v = self.sounding_voice();
        self.p.op_mask.store(self.op_mask(), Ordering::Relaxed);
        if let Ok(mut slot) = self.p.pending.lock() {
            // an edit queued behind a still-unread load keeps the load's reset
            let reset = reset || slot.as_ref().is_some_and(|p| p.reset);
            *slot = Some(Pending { voice: v.0, reset });
        }
    }

    /// Edits parameters of the edit buffer. Editing while comparing goes back to the edit buffer first.
    pub fn edit_fields(&mut self, set: &[(Field, i32)]) {
        self.compare = false;
        let mut changed = false;
        for &(f, v) in set {
            changed |= self.edit.set(f, v);
        }
        if changed {
            self.touched = true;
        }
        self.send(false);
    }

    pub fn edit_field(&mut self, f: Field, v: i32) {
        self.edit_fields(&[(f, v)]);
    }

    pub fn toggle_compare(&mut self) {
        self.compare = !self.compare;
        self.send(false);
        self.say(if self.compare { "B: THE STORED VOICE" } else { "A: YOUR EDIT" });
    }

    pub fn recall(&mut self) {
        self.edit = self.origin;
        self.compare = false;
        self.send(false);
        self.say("EDIT RECALLED FROM THE STORED VOICE");
    }

    pub fn set_op_on(&mut self, op: usize, on: bool) {
        self.op_on[op.min(5)] = on;
        self.touched = true;
        self.p.op_mask.store(self.op_mask(), Ordering::Relaxed);
    }

    pub fn set_macro(&mut self, i: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        if i < N_MACROS && (self.macros.0[i] - v).abs() > 1e-6 {
            self.macros.0[i] = v;
            self.send(false);
        }
    }

    pub fn hear(&mut self) {
        self.heard = true;
        self.p.hear.fetch_add(1, Ordering::Relaxed);
    }

    /// Writes the edit buffer into My Voices: over the voice it came from when that is in My Voices and the name is
    /// unchanged, otherwise as a new voice (so renaming is "save as").
    pub fn store(&mut self) -> Result<usize, String> {
        let ub = self.user_bank();
        let renamed = self.edit.name() != self.origin.name();
        let stored = self.edit;
        let slot = if self.bank == ub && !renamed && self.voice < self.banks[ub].voices.len() {
            self.voice
        } else if self.banks[ub].voices.len() < files::MAX_USER {
            self.banks[ub].voices.push(stored);
            self.banks[ub].voices.len() - 1
        } else {
            let e = "MY VOICES IS FULL (32): OPEN ONE OF THEM AND STORE OVER IT".to_string();
            self.say(&e);
            return Err(e);
        };
        self.banks[ub].voices[slot] = stored;
        self.origin = stored;
        self.bank = ub;
        self.voice = slot;
        self.compare = false;
        self.touched = true;
        match files::save_user_bank(&self.dir, &self.banks[ub].voices) {
            Ok(()) => {
                self.user_dirty = false;
                self.say(&format!("STORED AS MY VOICES {:02}", slot + 1));
                Ok(slot)
            }
            Err(e) => {
                self.user_dirty = true;
                self.say("STORED IN MEMORY, BUT THE FILE WOULD NOT WRITE");
                Err(e)
            }
        }
    }

    pub fn init_voice(&mut self) {
        let mut v = Dx7Voice::init();
        v.set_name("NEW VOICE");
        self.edit = v;
        self.compare = false;
        self.touched = true;
        self.send(false);
        self.say("INIT VOICE: A PLAIN SINE TO BUILD ON");
    }

    pub fn export_bank(&mut self) -> Result<PathBuf, String> {
        let b = self.banks.get(self.ui.browse_bank).ok_or("NO BANK")?;
        if b.voices.is_empty() {
            self.say("THAT BANK IS EMPTY");
            return Err("empty".into());
        }
        let bytes: Vec<u8> = b.voices.chunks(32).flat_map(bulk_dump).collect();
        let path = files::free_path(&files::export_dir(&self.dir), &files::safe_name(&b.name));
        files::write_atomic(&path, &bytes)?;
        self.say(&format!("WROTE {}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
        Ok(path)
    }

    pub fn export_voice(&mut self) -> Result<PathBuf, String> {
        let path = files::free_path(&files::export_dir(&self.dir), &files::safe_name(&self.edit.name()));
        files::write_atomic(&path, &single_dump(&self.edit))?;
        self.say(&format!("WROTE {}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
        Ok(path)
    }

    pub fn import(&mut self) -> (usize, usize) {
        let (banks, voices) = self.rescan();
        self.say(&if banks == 0 { "NOTHING NEW IN THE INBOX".to_string() } else { format!("IMPORTED {banks} BANKS, {voices} VOICES") });
        (banks, voices)
    }

    fn is_fav(&self, bank: &str, name: &str) -> bool {
        self.favs.iter().any(|(b, n)| b == bank && n == name)
    }

    pub fn toggle_fav(&mut self, bank: usize, idx: usize) {
        let Some(v) = self.banks.get(bank).and_then(|b| b.voices.get(idx)) else { return };
        let key = (self.banks[bank].name.clone(), v.name());
        if let Some(i) = self.favs.iter().position(|f| *f == key) {
            self.favs.remove(i);
        } else {
            self.favs.push(key);
        }
        let _ = files::save_favs(&self.dir, &self.favs);
    }

    /// The browse bank's voices that pass the search and the favourites filter.
    pub fn filtered(&self) -> Vec<(usize, String, bool)> {
        let Some(b) = self.banks.get(self.ui.browse_bank) else { return Vec::new() };
        let q = self.ui.search.to_lowercase();
        b.voices
            .iter()
            .enumerate()
            .map(|(i, v)| (i, v.name(), self.is_fav(&b.name, &v.name())))
            .filter(|(_, n, f)| (q.is_empty() || n.to_lowercase().contains(&q)) && (!self.ui.fav_only || *f))
            .collect()
    }

    pub fn say(&mut self, s: &str) {
        self.status = s.to_string();
        self.status_age = 0;
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    // ------------------------------------------------------------------------------------------ touch

    /// The output as the audio thread wrote it, at most 240 samples across the last block (the old Rove graph's
    /// waveform). The audio thread only `try_lock`s this buffer, so waiting for it here is brief.
    fn wave(&self) -> Vec<f32> {
        self.p
            .output
            .lock()
            .map(|data| {
                let stride = (data.len() / 240).max(1);
                data.iter().step_by(stride).take(240).map(|v| v.clamp(-1.0, 1.0)).collect()
            })
            .unwrap_or_default()
    }

    fn bend_range(&self) -> i32 {
        self.p.bend_range.load(Ordering::Relaxed).clamp(1, 12)
    }

    /// Where the grid layer is: KEYS 0, CONTROLS 1, MOMENTS 2.
    fn layer_index(&self) -> usize {
        match self.kit.layer_label() {
            "CONTROLS" => 1,
            "MOMENTS" => 2,
            _ => 0,
        }
    }

    pub fn set_layer(&mut self, ix: usize) {
        for _ in 0..4 {
            if self.layer_index() == ix.min(2) {
                break;
            }
            self.kit.next_layer();
        }
    }

    /// Every control of the app by index: its text and its 0 to 1 position (the kit's controls, then the ones only the
    /// slide has: bend range, touch, grid layer and pad lock).
    pub fn ctl(&self, k: usize) -> (String, f32) {
        match k {
            C_BENDRANGE => (format!("+-{} st", self.bend_range()), (self.bend_range() - 1) as f32 / 11.0),
            C_TOUCH => (format!("{:.0}%", self.p.touch.get() * 100.0), self.p.touch.get()),
            C_LAYER => (self.kit.layer_label().to_string(), self.layer_index() as f32 / 2.0),
            C_LOCK => (if self.lock { "ON" } else { "OFF" }.to_string(), self.lock as u8 as f32),
            C_SUSTAIN => (if self.p.sustain.load(Ordering::Relaxed) { "ON" } else { "OFF" }.to_string(), self.p.sustain.load(Ordering::Relaxed) as u8 as f32),
            C_OCTAVE => (format!("{:+}", self.octave()), (self.octave() + 3) as f32 / 6.0),
            _ => (self.text(k.min(N_CONTROLS - 1)).1, self.kit_norm(k.min(N_CONTROLS - 1)).unwrap_or(0.0)),
        }
    }

    /// Sets a control from a 0 to 1 position.
    pub fn set_ctl(&mut self, k: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match k {
            C_BENDRANGE => self.p.bend_range.store(1 + (v * 11.0).round() as i32, Ordering::Relaxed),
            C_TOUCH => self.p.touch.set(v),
            C_LAYER => self.set_layer((v * 2.0).round() as usize),
            C_LOCK => self.set_lock(v >= 0.5),
            _ => self.kit_set_norm(k.min(N_CONTROLS - 1), v),
        }
    }

    /// How many positions a control has when it is stepped (`None`: it runs smoothly).
    fn ctl_steps(k: usize) -> Option<usize> {
        match k {
            C_OCTAVE => Some(7),
            C_BENDRANGE => Some(12),
            C_LAYER => Some(3),
            C_SUSTAIN | C_LOCK => Some(2),
            _ => None,
        }
    }

    pub fn set_lock(&mut self, on: bool) {
        self.lock = on;
        if !on {
            let held: Vec<usize> = std::mem::take(&mut self.latched);
            for z in held {
                self.touch_note(z, false);
            }
        }
    }

    fn lit_name(&self) -> (String, String) {
        match self.ui.lit {
            Tgt::F(f) => {
                let v = self.shown();
                let op = match f {
                    Field::Op(o, _) => format!(" OP {}", o + 1),
                    _ => String::new(),
                };
                (format!("{}{}", f.label(), op), v.show(f))
            }
            Tgt::K(k) => {
                let name = match k {
                    C_LEVEL => "LEVEL",
                    C_BEND => "BEND",
                    C_MOD => "MOD",
                    C_PRESSURE => "PRESSURE",
                    C_OCTAVE => "OCTAVE",
                    C_SUSTAIN => "SUSTAIN",
                    C_BENDRANGE => "BEND RANGE",
                    C_TOUCH => "TOUCH",
                    C_LAYER => "GRID LAYER",
                    C_LOCK => "PAD LOCK",
                    C_BRIGHT..=C_MOTION => MACRO_NAMES[k - C_BRIGHT],
                    _ => "",
                };
                (name.to_uppercase(), self.ctl(k).0)
            }
        }
    }

    /// The categories of the VOICES screen and the voices of the chosen one: the preset sheet (the 96 factory voices by
    /// category, then everything else under Imported), each voice with where it lives.
    fn voices_view(&self) -> (Vec<String>, Vec<ui::CellInfo>) {
        let rows = self.sheet_rows();
        let cats = <Self as crate::app::PresetSource>::categories(self);
        let cat = cats.get(self.ui.cat.min(cats.len().saturating_sub(1))).cloned().unwrap_or_default();
        let here = (self.bank, self.voice);
        let cells = rows
            .iter()
            .enumerate()
            .filter(|(_, (_, e))| e.category == cat)
            .map(|(i, (at, e))| ui::CellInfo {
                idx: i,
                name: e.name.to_uppercase(),
                sub: match at {
                    Some((b, v)) => format!("BANK {} {:02}", b + 1, v + 1),
                    None => "NOT ON DISK".to_string(),
                },
                on: *at == Some(here),
            })
            .collect();
        (cats, cells)
    }

    fn model<'a>(&'a self, shown: &'a Dx7Voice) -> ui::Model<'a> {
        let (cats, cells) = self.voices_view();
        let (lit_name, lit_txt) = self.lit_name();
        ui::Model {
            v: shown,
            dark: self.dark,
            position: format!("{:02}", self.voice + 1),
            bank_name: self.bank_name(),
            slot: format!("{}/{}", if self.voices_in_bank() > 0 { self.voice + 1 } else { 0 }, self.voices_in_bank()),
            dirty: self.dirty(),
            compare: self.compare,
            op_on: self.op_on,
            k: (0..N_K).map(|k| self.ctl(k)).collect(),
            layer: self.kit.layer_label().to_string(),
            peak: self.p.peak.get(),
            sounding: self.p.voices.load(Ordering::Relaxed),
            wave: self.wave(),
            banks: self.banks.iter().map(|b| (b.name.clone(), b.voices.len(), b.user)).collect(),
            loaded: Some((self.bank, self.voice)),
            list: self.filtered(),
            cats,
            cells,
            heard: self.heard,
            status: &self.status,
            lit_name,
            lit_txt,
        }
    }

    /// For the pictures and the walkthrough: show a screen (the rest picture, `slint_extra`, is on it).
    pub fn preview_panel(&mut self, panel: usize) {
        self.ui.kb = None;
        self.at = panel.min(ui::SCREENS - 1);
        self.focus = None;
    }

    /// For the pictures: press (and optionally release) the first widget that does `act`. False when none does.
    pub fn preview_tap(&mut self, act: ui::Act, release: bool) -> bool {
        match self.widgets().into_iter().find(|w| w.act == Some(act)) {
            Some(w) => {
                let (x, y) = w.r.center();
                let off = ui::SPEC.rest_offset(self.at, ui::W);
                let x = if w.fixed { x } else { x - off };
                self.pointer_at(x, y, off);
                if release {
                    self.pointer(-1.0, -1.0);
                }
                true
            }
            None => false,
        }
    }

    /// Every widget on the canvas now (what is drawn, and what a touch can land on), in canvas coordinates except the
    /// `fixed` ones (header, keyboard), which are in window coordinates.
    pub fn widgets(&self) -> Vec<ui::Wd> {
        let shown = self.shown();
        ui::build(&self.model(&shown), &self.ui)
    }

    /// The window of the canvas at `view_x`, 800 x 432 RGBA, with the position bar.
    pub fn paint_at(&mut self, view_x: i32) -> Vec<u8> {
        let shown = self.shown();
        let m = self.model(&shown);
        let ws = ui::build(&m, &self.ui);
        let mut c = crate::apps::pedalboard::canvas::Canvas::new(ui::W as usize, ui::H as usize);
        ui::paint(&mut c, &m, &self.ui, &ws, view_x);
        c.px
    }

    /// The window at rest on the screen `at` (what the launcher and the pictures show).
    pub fn paint(&mut self) -> Vec<u8> {
        let x = ui::SPEC.rest_offset(self.at, ui::W).round() as i32;
        self.paint_at(x)
    }

    /// A finger at window (x, y) with the view at 0: down, moving, and (-1, -1) when lifted.
    pub fn pointer(&mut self, x: f32, y: f32) {
        self.pointer_at(x, y, 0.0);
    }

    /// A finger at window (x, y) with the view at `view_x` when it came down. True when the press landed on a control.
    pub fn pointer_at(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        if x < 0.0 || y < 0.0 {
            self.release_finger();
            return false;
        }
        if self.drag.is_some() {
            // the latched view: the control stays under the finger however far the view has moved since
            let cx = x + self.view;
            self.drag_to(cx, y);
            return true;
        }
        if self.down {
            return false;
        }
        self.down = true;
        self.view = view_x;
        let hit = self.press(x, y);
        if !hit {
            // nothing took it: the finger is the shell's (it pans), and a later move is not ours
            self.down = false;
        }
        hit
    }

    fn release_finger(&mut self) {
        match self.drag.take() {
            Some(Drag::Hero { zone }) => {
                if !self.lock {
                    self.touch_note(zone, false);
                }
                self.p.pressure.set(0.0);
            }
            Some(Drag::Macro { tgt: Tgt::K(C_BEND), .. }) => self.p.bend.set(0.0),
            _ => {}
        }
        self.down = false;
    }

    /// A pad of the on-screen keyboard (a zone of the spectrum): zone 0 is C3 and each zone is a semitone, as the pads.
    fn touch_note(&mut self, zone: usize, on: bool) {
        let note = pad_note(crate::pad_order::pad_of(zone.min(15)), self.octave());
        let vel = if on { ((self.p.touch.get() * 127.0).round() as u8).clamp(1, 127) } else { 0 };
        self.keys.queue.push(&[NoteEvent { note, velocity: vel }]);
        if on {
            self.heard = true;
        }
    }

    fn press(&mut self, x: f32, y: f32) -> bool {
        let ws = self.widgets();
        for w in ws.iter().rev() {
            let cx = if w.fixed { x } else { x + self.view };
            if !w.r.contains(cx, y) {
                continue;
            }
            match &w.kind {
                ui::Kind::HdrSpec => {
                    // on HOME the header holds the voice and bank steppers
                    if self.view < 300.0 {
                        for (r, a) in ui::home_header_buttons() {
                            if r.contains(x, y) {
                                self.act(a);
                                return true;
                            }
                        }
                    }
                    return false;
                }
                ui::Kind::HdrWire => {
                    let area = ui::header_wire_area();
                    let cs = ui::draw_alg_centres(self.edit.algorithm(), area, ui::HDR_NODE);
                    let near = (0..6).map(|o| (o, ((cs[o].0 - x).powi(2) + (cs[o].1 - y).powi(2)).sqrt())).filter(|(_, d)| *d < 14.0).min_by(|a, b| a.1.total_cmp(&b.1));
                    match near {
                        Some((o, _)) => self.act(Act::SelOp(o)),
                        None => self.act(Act::Goto(ui::S_ALG)),
                    }
                    return true;
                }
                ui::Kind::Hero => {
                    let zone = (((cx - 24.0) / 47.0).floor().max(0.0) as usize).min(15);
                    self.set_pressure_from(y);
                    self.ui.lit = Tgt::K(C_PRESSURE);
                    if self.lock {
                        if let Some(i) = self.latched.iter().position(|z| *z == zone) {
                            self.latched.remove(i);
                            self.touch_note(zone, false);
                        } else {
                            self.latched.push(zone);
                            self.touch_note(zone, true);
                        }
                        self.drag = Some(Drag::Hero { zone });
                    } else {
                        self.touch_note(zone, true);
                        self.drag = Some(Drag::Hero { zone });
                    }
                    return true;
                }
                ui::Kind::Macro { tgt, v, .. } => {
                    self.ui.lit = *tgt;
                    self.drag = Some(Drag::Macro { tgt: *tgt, x0: cx, v0: *v });
                    return true;
                }
                ui::Kind::Col(c) => {
                    if let Tgt::F(Field::Op(o, _)) = c.tgt {
                        if self.ui.sel != o as usize && !(matches!(w.act, Some(Act::OpOn(_)))) {
                            self.ui.sel = o as usize;
                        }
                    }
                    self.ui.lit = c.tgt;
                    if let Some(a) = w.act {
                        self.act(a);
                        return true;
                    }
                    if c.sw {
                        self.act(Act::Flip(c.tgt));
                        return true;
                    }
                    self.drag = Some(Drag::Col { tgt: c.tgt, y0: y, v0: c.v });
                    return true;
                }
                ui::Kind::EgCard { op, .. } => {
                    self.ui.sel = *op;
                    let shown = self.shown();
                    let (rt, lv) = ui::env_values(&shown, false, *op);
                    let geo = ui::card_geo(*op);
                    if let Some(pt) = ui::env_handle_at(&geo, rt, lv, cx, y, 26.0) {
                        self.ui.lit = Tgt::F(Field::Op(*op as u8, OpF::Level(pt as u8 - 1)));
                        self.drag = Some(Drag::Env { peg: false, op: *op, pt });
                    }
                    return true;
                }
                ui::Kind::EgBig => {
                    let shown = self.shown();
                    let (rt, lv) = ui::env_values(&shown, true, 0);
                    let geo = ui::peg_geo();
                    if let Some(pt) = ui::env_handle_at(&geo, rt, lv, cx, y, 32.0) {
                        self.ui.lit = Tgt::F(Field::G(GlobF::PegLevel(pt as u8 - 1)));
                        self.drag = Some(Drag::Env { peg: true, op: 0, pt });
                        return true;
                    }
                    return false;
                }
                _ => {
                    if let Some(a) = w.act {
                        self.act(a);
                        return true;
                    }
                }
            }
        }
        false
    }

    fn set_pressure_from(&mut self, y: f32) {
        self.p.pressure.set(((282.0 - y) / 170.0).clamp(0.0, 1.0));
    }

    /// `x` is a canvas x.
    fn drag_to(&mut self, x: f32, y: f32) {
        match self.drag {
            Some(Drag::Col { tgt, y0, v0 }) => {
                let v = (v0 + (y0 - y) / ui::CH as f32).clamp(0.0, 1.0);
                self.set_tgt(tgt, v);
            }
            Some(Drag::Macro { tgt, x0, v0 }) => {
                let v = (v0 + (x - x0) / 190.0).clamp(0.0, 1.0);
                self.set_tgt(tgt, v);
            }
            Some(Drag::Hero { zone }) => {
                let wx = x - self.view;
                // the finger's x on screen: the hero is on HOME, canvas x 0 to 800
                let _ = wx;
                let now = (((x - 24.0) / 47.0).floor().max(0.0) as usize).min(15);
                self.set_pressure_from(y);
                if now != zone && !self.lock {
                    self.touch_note(zone, false);
                    self.touch_note(now, true);
                    self.drag = Some(Drag::Hero { zone: now });
                }
            }
            Some(Drag::Env { peg, op, pt }) => {
                let shown = self.shown();
                let (rt, lv) = ui::env_values(&shown, peg, op);
                let g = if peg { ui::peg_geo() } else { ui::card_geo(op) };
                let level = g.level_at(y) as i32;
                let lf = move |i: u8| if peg { Field::G(GlobF::PegLevel(i)) } else { Field::Op(op as u8, OpF::Level(i)) };
                let rf = move |i: u8| if peg { Field::G(GlobF::PegRate(i)) } else { Field::Op(op as u8, OpF::Rate(i)) };
                let prev = g.points(rt, lv)[pt - 1].0;
                let rate = g.rate_at(prev, pt, x) as i32;
                self.edit_fields(&[(lf(pt as u8 - 1), level), (rf(pt as u8 - 1), rate)]);
            }
            None => {}
        }
    }

    /// Sets a target from a 0 to 1 position (a pipe's relative drag).
    pub fn set_tgt(&mut self, tgt: Tgt, v: f32) {
        match tgt {
            Tgt::F(f) => {
                let max = f.max() as f32;
                self.edit_field(f, (v * max).round() as i32);
            }
            Tgt::K(k) => match Self::ctl_steps(k) {
                Some(n) => self.set_ctl(k, ((v * (n - 1) as f32).round()) / (n - 1) as f32),
                None => self.set_ctl(k, v),
            },
        }
    }

    fn flip(&mut self, t: Tgt) {
        match t {
            Tgt::F(f) => {
                let v = 1 - self.edit.get(f).min(1) as i32;
                self.edit_field(f, v);
            }
            Tgt::K(C_SUSTAIN) => {
                let on = !self.p.sustain.load(Ordering::Relaxed);
                self.p.sustain.store(on, Ordering::Relaxed);
            }
            Tgt::K(C_LOCK) => {
                let on = !self.lock;
                self.set_lock(on);
            }
            Tgt::K(C_LAYER) => self.kit.next_layer(),
            Tgt::K(k) => {
                let v = self.ctl(k).1;
                self.set_ctl(k, if v >= 0.5 { 0.0 } else { 1.0 });
            }
        }
    }

    /// One real mutation of the edit buffer: every operator's level, ratio fine, detune and release nudged a little,
    /// the feedback and the LFO depths too. The same seed gives the same voice.
    pub fn mutate_voice(&mut self, seed: u64) {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move |range: i32| -> i32 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % (2 * range as u64 + 1)) as i32 - range
        };
        let v = self.shown();
        let mut set: Vec<(Field, i32)> = Vec::new();
        for op in 0..6u8 {
            let car = algo::all()[v.algorithm()].is_carrier(op as usize);
            let out = Field::Op(op, OpF::Out);
            if v.get(out) > 0 {
                set.push((out, v.get(out) as i32 + next(if car { 6 } else { 14 })));
            }
            let det = Field::Op(op, OpF::Detune);
            set.push((det, v.get(det) as i32 + next(2)));
            let r4 = Field::Op(op, OpF::Rate(3));
            set.push((r4, v.get(r4) as i32 + next(10)));
            let r1 = Field::Op(op, OpF::Rate(0));
            set.push((r1, v.get(r1) as i32 + next(8)));
        }
        let fb = Field::G(GlobF::Feedback);
        set.push((fb, v.get(fb) as i32 + next(1)));
        let lp = Field::G(GlobF::LfoPitch);
        set.push((lp, v.get(lp) as i32 + next(10)));
        self.edit_fields(&set);
        self.say("MUTATED: A NEW NEIGHBOUR OF THIS VOICE");
    }

    fn next_seed(&mut self) -> u64 {
        self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.rng >> 11
    }

    pub fn toggle_theme(&mut self) {
        self.dark = !self.dark;
        let _ = files::save_theme(&self.dir, self.dark);
    }

    pub fn act(&mut self, a: Act) {
        match a {
            Act::Prev => self.step_voice(-1),
            Act::Next => self.step_voice(1),
            Act::BankPrev => self.step_bank(-1),
            Act::BankNext => self.step_bank(1),
            Act::Compare => self.toggle_compare(),
            Act::Store => {
                let _ = self.store();
            }
            Act::Hear => self.hear(),
            Act::Theme => self.toggle_theme(),
            Act::Goto(s) => self.focus = Some(s.min(ui::SCREENS - 1)),
            Act::SelOp(op) => self.ui.sel = op.min(5),
            Act::OpStep => self.ui.sel = (self.ui.sel + 1) % 6,
            Act::Page(s, p) => self.ui.page[s.min(ui::SCREENS - 1)] = p,
            Act::Cat(i) => {
                self.ui.cat = i;
                self.ui.cell_top = 0;
            }
            Act::CatScroll(d) => self.ui.cat_top = (self.ui.cat_top as i32 + d).max(0) as usize,
            Act::Cell(i) => {
                <Self as crate::app::PresetSource>::load(self, i);
            }
            Act::CellScroll(d) => {
                let n = self.voices_view().1.len();
                self.ui.cell_top = (self.ui.cell_top as i32 + d * 16).clamp(0, n.saturating_sub(1) as i32) as usize;
            }
            Act::AlgPick(i) => self.edit_field(Field::G(GlobF::Algorithm), i as i32),
            Act::OpOn(op) => {
                let on = !self.op_on[op.min(5)];
                self.set_op_on(op, on);
            }
            Act::Flip(t) => self.flip(t),
            Act::Random => {
                let seed = self.next_seed();
                <Self as crate::app::PresetSource>::randomize(self, seed);
            }
            Act::Mutate => {
                let seed = self.next_seed();
                self.mutate_voice(seed);
            }
            Act::OpenSheet => {
                self.ui.sheet = true;
                self.ui.browse_bank = self.bank;
                self.ui.bank_top = self.bank.saturating_sub(4).min(self.banks.len().saturating_sub(5));
                self.ui.voice_top = 0;
                self.focus = Some(ui::S_VOICES);
            }
            Act::CloseSheet => self.ui.sheet = false,
            Act::Bank(i) => {
                self.ui.browse_bank = i.min(self.banks.len() - 1);
                self.ui.voice_top = 0;
            }
            Act::Voice(i) => {
                let b = self.ui.browse_bank;
                self.load_at(b, i);
            }
            Act::Fav(i) => {
                let b = self.ui.browse_bank;
                self.toggle_fav(b, i);
            }
            Act::FavOnly => {
                self.ui.fav_only = !self.ui.fav_only;
                self.ui.voice_top = 0;
            }
            Act::Search => self.ui.kb = Some(Kb::Search),
            Act::Key(c) => match self.ui.kb {
                Some(Kb::Search) => {
                    self.ui.search.push(c);
                    self.ui.voice_top = 0;
                }
                Some(Kb::Name) => {
                    if self.ui.name_buf.chars().count() < 10 {
                        self.ui.name_buf.push(c);
                    }
                }
                None => {}
            },
            Act::KeySpace => match self.ui.kb {
                Some(Kb::Search) => self.ui.search.push(' '),
                Some(Kb::Name) if self.ui.name_buf.chars().count() < 10 => self.ui.name_buf.push(' '),
                _ => {}
            },
            Act::KeyBack => {
                match self.ui.kb {
                    Some(Kb::Search) => {
                        self.ui.search.pop();
                    }
                    Some(Kb::Name) => {
                        self.ui.name_buf.pop();
                    }
                    None => {}
                }
                self.ui.voice_top = 0;
            }
            Act::KeyDone => {
                if self.ui.kb == Some(Kb::Name) {
                    let n = self.ui.name_buf.trim().to_string();
                    if !n.is_empty() {
                        self.compare = false;
                        self.edit.set_name(&n);
                        self.touched = true;
                    }
                }
                self.ui.kb = None;
            }
            Act::KeyCancel => {
                if self.ui.kb == Some(Kb::Search) {
                    self.ui.search.clear();
                }
                self.ui.kb = None;
            }
            Act::BankScroll(d) => {
                let max = self.banks.len().saturating_sub(5);
                self.ui.bank_top = (self.ui.bank_top as i32 + d).clamp(0, max as i32) as usize;
            }
            Act::VoiceScroll(d) => {
                let max = self.filtered().len().saturating_sub(5);
                self.ui.voice_top = (self.ui.voice_top as i32 + d * 5).clamp(0, max as i32) as usize;
            }
            Act::Recall => self.recall(),
            Act::ExportBank => {
                let _ = self.export_bank();
            }
            Act::ExportVoice => {
                let _ = self.export_voice();
            }
            Act::Import => {
                self.import();
            }
            Act::Rename => {
                self.ui.name_buf = self.edit.name().to_uppercase();
                self.ui.kb = Some(Kb::Name);
            }
            Act::Init => self.init_voice(),
        }
    }

    /// The platter, once a frame: turns the lit value. A turn is the whole range for a smooth control (a hundred steps
    /// for a 0 to 99 parameter), a step per notch of about 30 degrees for a stepped one; L1 held is five times finer.
    fn ride_platter(&mut self, r: &crate::platter::Reading, fine: bool) {
        if !(r.present && r.touched) {
            self.last_angle = None;
            return;
        }
        let Some(prev) = self.last_angle.replace(r.angle) else { return };
        let d = (r.angle - prev) / std::f64::consts::TAU * if fine { 0.2 } else { 1.0 };
        if d == 0.0 {
            return;
        }
        match self.ui.lit {
            Tgt::F(f) => {
                let max = f.max() as f64;
                self.acc += d * if max <= 12.0 { 12.0 } else { 100.0 };
                let n = self.acc.trunc();
                if n != 0.0 {
                    self.acc -= n;
                    let cur = self.edit.get(f) as i32;
                    self.edit_field(f, cur + n as i32);
                }
            }
            Tgt::K(k) => match Self::ctl_steps(k) {
                Some(levels) => {
                    self.acc += d * 12.0;
                    let n = self.acc.trunc();
                    if n != 0.0 {
                        self.acc -= n;
                        let cur = (self.ctl(k).1 * (levels - 1) as f32).round() as i32;
                        let to = (cur + n as i32).clamp(0, levels as i32 - 1);
                        self.set_ctl(k, to as f32 / (levels - 1) as f32);
                    }
                }
                None => {
                    let v = self.ctl(k).1 + d as f32;
                    self.set_ctl(k, v);
                }
            },
        }
    }

    /// Keeps what is worth keeping: the edit buffer and where it came from, and the player's bank if a write failed.
    fn keep(&mut self) {
        if self.user_dirty {
            let ub = self.user_bank();
            if files::save_user_bank(&self.dir, &self.banks[ub].voices).is_ok() {
                self.user_dirty = false;
            }
        }
        if self.touched {
            let at = (self.bank_name(), self.voice);
            if files::save_edit(&self.dir, &self.edit, &at).is_ok() {
                self.touched = false;
            }
        }
    }

    fn octave(&self) -> i32 {
        self.p.octave.load(Ordering::Relaxed)
    }

    fn level(&self) -> f32 {
        self.p.level.get().clamp(0.0, 1.0)
    }
    fn bend(&self) -> f32 {
        (self.p.bend.get() + self.p.cv[0].get() * 2.0).clamp(-1.0, 1.0)
    }
    fn modwheel(&self) -> f32 {
        (self.p.modwheel.get() + self.p.cv[1].get()).clamp(0.0, 1.0)
    }
    fn pressure(&self) -> f32 {
        (self.p.pressure.get() + self.p.cv[2].get()).clamp(0.0, 1.0)
    }

    fn text(&self, i: usize) -> (String, String) {
        match i {
            C_VOICE => ("Voice".into(), format!("{} {}/{}", self.voice_name(), if self.voices_in_bank() > 0 { self.voice + 1 } else { 0 }, self.voices_in_bank())),
            C_BANK => ("Bank".into(), format!("{} {}/{}", self.bank_name(), self.bank + 1, self.banks.len())),
            C_LEVEL => ("Level".into(), format!("{:.0}%", self.level() * 100.0)),
            C_BEND => ("Bend".into(), format!("{:+.1} st", self.bend() * self.bend_range() as f32)),
            C_MOD => ("Mod".into(), format!("{:.0}%", self.modwheel() * 100.0)),
            C_PRESSURE => ("Pressure".into(), format!("{:.0}%", self.pressure() * 100.0)),
            C_OCTAVE => ("Octave".into(), format!("{:+}", self.octave())),
            C_SUSTAIN => ("Sustain".into(), if self.p.sustain.load(Ordering::Relaxed) { "on" } else { "off" }.into()),
            _ => {
                let k = (i - C_BRIGHT).min(N_MACROS - 1);
                (MACRO_NAMES[k].into(), format!("{:+.0}%", (self.macros.0[k] - 0.5) * 200.0))
            }
        }
    }

    fn rows(&self) -> Vec<(String, String, bool)> {
        (0..N_CONTROLS)
            .map(|i| {
                let (n, v) = self.text(i);
                (n, v, false)
            })
            .collect()
    }

    fn edit_continuous(&mut self, i: usize, d: i32) {
        let step = d as f32 * 0.01 * self.sensitivity.get().max(0.01) * 10.0;
        match i {
            C_LEVEL => self.p.level.set((self.p.level.get() + step).clamp(0.0, 1.0)),
            C_BEND => self.p.bend.set((self.p.bend.get() + step * 2.0).clamp(-1.0, 1.0)),
            C_MOD => self.p.modwheel.set((self.p.modwheel.get() + step).clamp(0.0, 1.0)),
            C_PRESSURE => self.p.pressure.set((self.p.pressure.get() + step).clamp(0.0, 1.0)),
            C_BRIGHT..=C_MOTION => {
                let k = i - C_BRIGHT;
                self.set_macro(k, self.macros.0[k] + step);
            }
            _ => {}
        }
    }
}

impl PlayHost for DexedApp {
    fn kit_control_count(&self) -> usize {
        N_CONTROLS
    }
    fn kit_label(&self, i: usize) -> String {
        self.text(i.min(N_CONTROLS - 1)).0
    }
    fn kit_value(&self, i: usize) -> String {
        self.text(i.min(N_CONTROLS - 1)).1
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        Some(match i {
            C_VOICE => if self.voices_in_bank() > 1 { self.voice as f32 / (self.voices_in_bank() - 1) as f32 } else { 0.0 },
            C_BANK => if self.banks.len() > 1 { self.bank as f32 / (self.banks.len() - 1) as f32 } else { 0.0 },
            C_LEVEL => self.p.level.get(),
            C_BEND => (self.p.bend.get() + 1.0) / 2.0,
            C_MOD => self.p.modwheel.get(),
            C_PRESSURE => self.p.pressure.get(),
            C_OCTAVE => (self.octave() + 3) as f32 / 6.0,
            C_SUSTAIN => self.p.sustain.load(Ordering::Relaxed) as u8 as f32,
            C_BRIGHT..=C_MOTION => self.macros.0[i - C_BRIGHT],
            _ => return None,
        })
    }
    fn kit_stepped(&self, i: usize) -> bool {
        matches!(i, C_VOICE | C_BANK | C_OCTAVE | C_SUSTAIN)
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        match i {
            C_VOICE => self.step_voice(delta),
            C_BANK => self.step_bank(delta),
            C_OCTAVE => self.p.octave.store((self.octave() + delta.signum()).clamp(-3, 3), Ordering::Relaxed),
            C_SUSTAIN => {
                if delta != 0 {
                    self.p.sustain.store(delta > 0, Ordering::Relaxed);
                }
            }
            _ => self.edit_continuous(i, delta),
        }
    }
    fn kit_reset(&mut self, i: usize) {
        match i {
            C_VOICE => {
                self.load_at(self.bank, 0);
            }
            C_LEVEL => self.p.level.set(0.8),
            C_BEND => self.p.bend.set(0.0),
            C_MOD => self.p.modwheel.set(0.0),
            C_PRESSURE => self.p.pressure.set(0.0),
            C_OCTAVE => self.p.octave.store(0, Ordering::Relaxed),
            C_SUSTAIN => self.p.sustain.store(false, Ordering::Relaxed),
            C_BRIGHT..=C_MOTION => self.set_macro(i - C_BRIGHT, 0.5),
            _ => {}
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match i {
            C_VOICE => {
                let n = self.voices_in_bank();
                if n > 0 {
                    let target = (v * (n - 1) as f32).round() as usize;
                    if target != self.voice {
                        self.load_at(self.bank, target);
                    }
                }
            }
            C_BANK => {
                if self.banks.len() > 1 {
                    let target = (v * (self.banks.len() - 1) as f32).round() as usize;
                    if target != self.bank && !self.banks[target].voices.is_empty() {
                        self.load_at(target, 0);
                    }
                }
            }
            C_LEVEL => self.p.level.set(v),
            C_BEND => self.p.bend.set(v * 2.0 - 1.0),
            C_MOD => self.p.modwheel.set(v),
            C_PRESSURE => self.p.pressure.set(v),
            C_OCTAVE => self.p.octave.store((v * 6.0).round() as i32 - 3, Ordering::Relaxed),
            C_SUSTAIN => self.p.sustain.store(v >= 0.5, Ordering::Relaxed),
            C_BRIGHT..=C_MOTION => self.set_macro(i - C_BRIGHT, v),
            _ => {}
        }
    }
    fn kit_line(&self) -> String {
        format!("{} / {}", self.bank_name(), self.voice_name())
    }
    fn kit_pad_label(&self, _layer: u8, pad: usize) -> String {
        crate::util::note_name(pad_note(pad, self.octave()) as i32)
    }
    fn kit_pad_color(&self, _layer: u8, pad: usize, held: bool) -> crate::led_output::PadColor {
        use crate::led_output::PadColor;
        if held {
            PadColor::Green
        } else if pad_note(pad, self.octave()) % 12 == 0 {
            PadColor::Blue
        } else {
            PadColor::Off
        }
    }
}

impl App for DexedApp {
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        let mut rows = crate::app::play_kit::settings_of(self);
        rows.extend(self.pan.rows().into_iter().map(|(l, v)| crate::app::Setting { label: l.to_string(), value: v }));
        rows
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        let mut shapes = crate::app::play_kit::setting_shapes_of(self);
        let n = self.pan.norms();
        shapes.push(crate::app::RowShape::Slider(n[0]));
        shapes.push(crate::app::RowShape::choice(n[1] as usize, 2));
        shapes.push(crate::app::RowShape::Toggle(self.pan.momentum));
        shapes.push(crate::app::RowShape::Toggle(self.pan.haptic));
        shapes
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        let mut v = crate::app::play_kit::params_of(self);
        v.extend(self.pan.rows().into_iter().map(|(l, val)| crate::app::Param { label: l.to_string(), value: val, norm: None }));
        v
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        crate::app::play_kit::restore_in(self, saved);
        let rows: Vec<(String, String)> = saved.iter().map(|p| (p.label.clone(), p.value.clone())).collect();
        if rows.iter().any(|(l, _)| l.starts_with("Pan: ")) {
            self.pan = crate::ui_kit::pan::PanSettings::from_rows(&rows);
        }
    }
    fn presets(&mut self) -> Option<&mut dyn crate::app::PresetSource> {
        Some(self)
    }
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(self.instrument_settings())
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if index >= N_CONTROLS {
            self.pan.adjust(index - N_CONTROLS, delta);
        } else {
            crate::app::play_kit::adjust_in(self, index, delta)
        }
    }
    fn supports_pad_lock(&self) -> bool {
        true
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn play_column(&self) -> Option<crate::app::PlayColumn> {
        (!self.kit.menu).then(|| self.kit.column(self))
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(self.kit.layer_label())
    }
    fn toggle_grid_mode(&mut self) {
        self.kit.next_layer();
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.kit.led_overlay(self)
    }
    fn on_exit(&mut self) {
        self.release_finger();
        self.set_lock(false);
        self.keep();
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn tick(&mut self, input: &Input) {
        self.status_age = self.status_age.saturating_add(1);
        if self.status_age > 180 && !self.status.is_empty() {
            self.status.clear();
        }
        if !self.heard && (input.grid.iter().any(|&g| g) || input.midi_keys.0.iter().any(|&k| k > 0)) {
            self.heard = true;
        }
        let fine = input.shoulders[0];
        self.ride_platter(&input.platter, fine);
        let mut play = std::mem::take(&mut self.kit);
        // the D-pad's left / right turn the focused dial; one that turns nothing (the dial is at its end, so this
        // is "the panel's edge") hops a panel instead
        let focused = play.focus_control();
        let before = focused.and_then(|c| self.kit_norm(c));
        let step = play.tick(self, input);
        if input.nav_x != 0 && !step.menu && !input.shoulders[0] {
            let after = focused.and_then(|c| self.kit_norm(c));
            if before == after {
                self.hop = input.nav_x.signum();
            }
        }
        self.kit = play;
        let octave = self.octave();
        let mut keyed = step.input.clone();
        keyed.midi_keys = input.midi_keys;
        self.keys.update(&keyed, step.native.is_some(), |p| pad_note(p, octave));
        if step.menu {
            let input = &step.input;
            self.list.navigate_input(input, N_CONTROLS, self.nav.get() as i32);
            let sel = self.list.selected.min(N_CONTROLS - 1);
            self.kit_edit(sel, input.knob2);
            if input.knob2_press {
                self.kit_reset(sel);
            }
        }
    }
    fn draw(&mut self, f: &mut FrameBuffer) {
        f.clear(BG).ok();
        Text::new(APP_NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INK)).draw(f).ok();
        if self.kit.menu {
            let r: Vec<(String, String)> = self.rows().into_iter().map(|(a, b, _)| (a, b)).collect();
            self.list.draw_themed(f, 16, 44, 24, r.len(), &r, BG, DIM, ACCENT);
        } else if let Some(col) = self.play_column() {
            let pal = kit::draw::Palette { bg: BG, ink: INK, accent: ACCENT, dim: DIM, faint: FAINT };
            kit::draw::column(f, &col, 16, 40, 350, 280, pal);
        }
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let clip = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        Text::new(&clip(&self.bank_name(), 38), Point::new(384, 60), MonoTextStyle::new(&SPLEEN_6X12, INK)).draw(f).ok();
        Text::new(&clip(&self.voice_name(), 38), Point::new(384, 80), MonoTextStyle::new(&SPLEEN_6X12, ACCENT)).draw(f).ok();
        if let Some(bank) = self.banks.get(self.bank) {
            for k in 0..9usize {
                let idx = self.voice as i32 - 4 + k as i32;
                if idx < 0 || idx as usize >= bank.voices.len() {
                    continue;
                }
                let style = if idx as usize == self.voice { MonoTextStyle::new(&SPLEEN_6X12, ACCENT) } else { dim };
                Text::new(&clip(&format!("{:>3} {}", idx + 1, bank.voices[idx as usize].name()), 38), Point::new(384, 110 + k as i32 * 15), style).draw(f).ok();
            }
        }
        let level = self.p.peak.get().clamp(0.0, 1.0).sqrt();
        Rectangle::new(Point::new(384, 290), Size::new(236, 8)).into_styled(PrimitiveStyle::with_stroke(DIM, 1)).draw(f).ok();
        Rectangle::new(Point::new(385, 291), Size::new((level * 234.0) as u32, 6)).into_styled(PrimitiveStyle::with_fill(ACCENT)).draw(f).ok();
        Text::new(&format!("{} voices", self.p.voices.load(Ordering::Relaxed)), Point::new(384, 316), dim).draw(f).ok();
    }
    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        // Everything that is not the shell's wide path (the launcher picture, the pictures, a host that does not pan)
        // gets the canvas at rest on one panel, with the shell's edge strips and slider drawn on it.
        if let Some(f) = self.focus.take() {
            self.at = f;
        }
        let at = self.at;
        match crate::ui_kit::pan::rest_picture(self, at) {
            Some(e) => crate::app::SlintExtra::Screen(e),
            None => crate::app::SlintExtra::None,
        }
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        Some(&ui::SPEC)
    }
    /// The slide draws its own bar (position only) and keeps the platter for the lit value.
    fn wide_own_bar(&self) -> bool {
        true
    }
    fn platter(&self) -> Option<crate::platter::Motor> {
        Some(crate::platter::Motor::OFF)
    }
    fn paint_window(&mut self, view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        self.paint_at(view_x)
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        self.pointer_at(x, y, view_x)
    }
    fn focus_panel(&mut self) -> Option<usize> {
        self.focus.take()
    }
    fn take_panel_hop(&mut self) -> i32 {
        std::mem::take(&mut self.hop)
    }
    fn wide_modal(&self) -> bool {
        self.ui.kb.is_some()
    }
    fn pan_settings(&self) -> crate::ui_kit::pan::PanSettings {
        self.pan
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of(self, &self.slint_rows())
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        let handle = unsafe { dexed_create(self.p.rate.get() as c_double) };
        Some(Box::new(Processor {
            p: Arc::clone(&self.p),
            notes: Arc::clone(&self.keys.queue),
            handle,
            mono: vec![0.0; CHUNK],
            last_sustain: false,
            master_prev: 0.0,
            raw_prev: 0.0,
            last_mask: 0x3F,
            last_hear: 0,
            hear_left: 0,
            jacks: self.p.jacks.clone(),
            map: crate::modbus::NoteMap::new(),
            trig: crate::modbus::TrigNote::new(),
        }))
    }
}

const CHUNK: usize = 1024;

/// The voices are summed at full scale, so a chord on a bright patch goes past 1.0 and would clip hard at the device
/// (a crackle, not a tone). Below 0.6 the signal passes untouched; above it, it bends smoothly toward 1.0.
fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.6;
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh())
    }
}

struct Processor {
    p: Arc<Shared>,
    notes: Arc<super::mi_kit::NoteQueue>,
    handle: *mut c_void,
    mono: Vec<f32>,
    last_sustain: bool,
    /// Last block's master gain, so a level change glides across the block instead of stepping (a step is a click on a
    /// sounding note).
    master_prev: f32,
    raw_prev: f32,
    last_mask: u8,
    last_hear: u32,
    /// Frames of the HEAR chord still to sound; 0 when it is not playing.
    hear_left: i64,
    jacks: crate::modbus::ModuleJacks,
    map: crate::modbus::NoteMap,
    trig: crate::modbus::TrigNote,
}

// The engine is only ever touched from the audio thread.
unsafe impl Send for Processor {}

impl Drop for Processor {
    fn drop(&mut self) {
        unsafe { dexed_destroy(self.handle) };
    }
}

impl AudioProcessor for Processor {
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        out.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 1000.0 {
            return;
        }
        self.p.rate.set(rate);
        let h = self.handle;
        unsafe { dexed_set_rate(h, rate as c_double) };
        if let Ok(mut slot) = self.p.pending.try_lock() {
            if let Some(v) = slot.take() {
                unsafe {
                    if v.reset {
                        // A new voice ends the old one's notes, as a program change on the hardware.
                        dexed_all_off(h);
                        dexed_load_unpacked_voice(h, v.voice.as_ptr());
                    } else {
                        // An edit: the notes already sounding follow it.
                        dexed_edit_voice(h, v.voice.as_ptr());
                    }
                }
            }
        }
        let mask = self.p.op_mask.load(Ordering::Relaxed);
        if mask != self.last_mask {
            unsafe { dexed_set_op_mask(h, mask as c_int) };
            self.last_mask = mask;
        }
        let octave = self.p.octave.load(Ordering::Relaxed);
        let frames = out.len() / channels;
        // HEAR: a chord for a moment, so the first tap is enough to hear the voice.
        let hear = self.p.hear.load(Ordering::Relaxed);
        if hear != self.last_hear {
            self.last_hear = hear;
            for n in HEAR_NOTES {
                let note = (n + octave * 12).clamp(0, 127) as c_int;
                unsafe {
                    dexed_note_off(h, note);
                    dexed_note_on(h, note, 92);
                }
            }
            self.hear_left = (rate * HEAR_SECONDS) as i64;
        } else if self.hear_left > 0 {
            self.hear_left -= frames as i64;
            if self.hear_left <= 0 {
                for n in HEAR_NOTES {
                    unsafe { dexed_note_off(h, (n + octave * 12).clamp(0, 127) as c_int) };
                }
            }
        }
        // V/Oct is read as each note starts and the Trig jack plays the last key as a held note.
        let fired = self.jacks.poll_trig();
        let semis = self.jacks.semitones();
        while let Some(e) = self.notes.pop() {
            let note = (e.note as i32 + octave * 12).clamp(0, 127) as u8;
            unsafe {
                if e.velocity > 0 {
                    self.trig.played(note);
                    dexed_note_on(h, self.map.on(note, semis) as c_int, e.velocity as c_int);
                } else {
                    dexed_note_off(h, self.map.off(note) as c_int);
                }
            }
        }
        for ev in self.trig.step(&self.jacks, fired, semis).into_iter().flatten() {
            unsafe {
                match ev {
                    crate::modbus::NoteEdge::On(n) => dexed_note_on(h, n as c_int, 100),
                    crate::modbus::NoteEdge::Off(n) => dexed_note_off(h, n as c_int),
                }
            }
        }
        let bend = (self.p.bend.get() + self.p.cv[0].get() * 2.0).clamp(-1.0, 1.0);
        let wheel = (self.p.modwheel.get() + self.p.cv[1].get()).clamp(0.0, 1.0);
        let pressure = (self.p.pressure.get() + self.p.cv[2].get()).clamp(0.0, 1.0);
        let sustain = self.p.sustain.load(Ordering::Relaxed);
        unsafe {
            dexed_controllers(h, (8192.0 + bend * 8191.0) as c_int, (wheel * 127.0) as c_int, 0, 0, (pressure * 127.0) as c_int, self.p.bend_range.load(Ordering::Relaxed).clamp(1, 12) as c_int);
            if sustain != self.last_sustain {
                dexed_sustain(h, sustain as c_int);
                self.last_sustain = sustain;
            }
        }
        let level = self.p.level.get().clamp(0.0, 1.0);
        // The Level jack is the voice's VCA: unpatched it is 1.0.
        // The audio bus carries the voice at its own level with the Mixer fader at unity (`raw`); only `master` has the fader.
        let raw = level * level * 2.0 * self.jacks.level();
        let master = (self.p.mix_level.get() + self.p.ext_mix_level.get()).clamp(0.0, 2.0) * raw;
        let raw_from = self.raw_prev;
        let raw_step = (raw - raw_from) / frames.max(1) as f32;
        self.raw_prev = raw;
        let mut peak = 0.0f32;
        // The bus buffer keeps its capacity between blocks, so refilling it doesn't allocate.
        let mut bus = self.p.output.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        let master_from = self.master_prev;
        let master_step = (master - master_from) / frames.max(1) as f32;
        self.master_prev = master;
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(CHUNK);
            unsafe { dexed_render(h, self.mono.as_mut_ptr(), n as c_int) };
            for k in 0..n {
                let gain = master_from + master_step * (done + k) as f32;
                let s = soft_limit(self.mono[k] * gain);
                let s = if s.is_finite() { s } else { 0.0 };
                peak = peak.max(s.abs());
                for o in out[(done + k) * channels..(done + k + 1) * channels].iter_mut() {
                    *o = s;
                }
                if let Some(b) = bus.as_mut() {
                    let r = soft_limit(self.mono[k] * (raw_from + raw_step * (done + k) as f32));
                    b.push(if r.is_finite() { r } else { 0.0 });
                }
            }
            done += n;
        }
        self.p.peak.set(peak);
        self.p.voices.store(unsafe { dexed_active_voices(h) }.max(0) as usize, Ordering::Relaxed);
    }
}

// ---- the shell's preset sheet: the 96 factory voices by category, every other bank's voices under "Imported" ----
const IMPORTED: &str = "Imported";

#[derive(serde::Deserialize)]
struct Listed {
    name: String,
    bank: String,
    voice: usize,
    category: String,
    #[serde(default)]
    character: String,
    #[serde(default)]
    purpose: String,
}
#[derive(serde::Deserialize)]
struct Listing {
    categories: Vec<String>,
    presets: Vec<Listed>,
}
fn listing() -> &'static Listing {
    static L: std::sync::OnceLock<Listing> = std::sync::OnceLock::new();
    L.get_or_init(|| serde_json::from_str(include_str!("../../../assets/presets/dexed.json")).expect("assets/presets/dexed.json"))
}

impl DexedApp {
    /// One row per sheet entry: where the voice lives now (`None` when its bank is not on disk) and how the sheet shows it.
    fn sheet_rows(&self) -> Vec<(Option<(usize, usize)>, crate::app::PresetEntry)> {
        let mut rows = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for l in &listing().presets {
            let at = self
                .banks
                .iter()
                .position(|b| b.name == l.bank)
                .filter(|&b| self.banks[b].voices.get(l.voice).is_some_and(|v| v.name().trim() == l.name.trim()))
                .map(|b| (b, l.voice));
            if let Some(a) = at {
                seen.insert(a);
            }
            rows.push((at, crate::app::PresetEntry { name: l.name.clone(), category: l.category.clone(), character: l.character.clone(), purpose: l.purpose.clone(), user: false }));
        }
        for (bi, b) in self.banks.iter().enumerate() {
            for (vi, v) in b.voices.iter().enumerate() {
                if !seen.contains(&(bi, vi)) {
                    rows.push((Some((bi, vi)), crate::app::PresetEntry { name: v.name(), category: IMPORTED.into(), character: b.name.clone(), purpose: format!("Voice {} from the bank {}.", vi + 1, b.name), user: false }));
                }
            }
        }
        rows
    }
}

impl crate::app::PresetSource for DexedApp {
    fn entries(&self) -> Vec<crate::app::PresetEntry> {
        self.sheet_rows().into_iter().map(|(_, e)| e).collect()
    }
    fn categories(&self) -> Vec<String> {
        let mut c = listing().categories.clone();
        if self.sheet_rows().iter().any(|(_, e)| e.category == IMPORTED) {
            c.push(IMPORTED.into());
        }
        c
    }
    fn current(&self) -> Option<usize> {
        self.sheet_rows().iter().position(|(at, _)| *at == Some((self.bank, self.voice)))
    }
    fn load(&mut self, idx: usize) -> bool {
        match self.sheet_rows().get(idx) {
            Some((Some((b, v)), _)) => {
                let (b, v) = (*b, *v);
                self.load_at(b, v)
            }
            _ => false,
        }
    }
    fn init(&mut self) {
        if let Some(b) = self.banks.iter().position(|b| !b.voices.is_empty()) {
            self.load_at(b, 0);
        }
    }
    fn save_user(&mut self, name: &str, _category: &str) -> Result<usize, String> {
        let n = name.trim();
        if !n.is_empty() {
            self.edit.set_name(n);
        }
        let slot = self.store()?;
        let ub = self.user_bank();
        self.sheet_rows().iter().position(|(at, _)| *at == Some((ub, slot))).ok_or_else(|| "stored, but not listed".to_string())
    }
    fn randomize(&mut self, seed: u64) {
        let n = self.sheet_rows().len();
        if n > 0 {
            let mut h = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            h ^= h >> 29;
            self.load((h % n as u64) as usize);
        }
    }
    fn mutate(&mut self, seed: u64) {
        let n = self.voices_in_bank();
        if n > 1 {
            let step = if seed % 2 == 0 { 1 } else { n - 1 };
            let v = (self.voice + step) % n;
            self.load_at(self.bank, v);
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(DexedApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get()))
}
