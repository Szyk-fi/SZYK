//! CONSTELLATION: a living chord cloud. A sky of three to seven stars, each pulsing at its own rate on its own set of
//! notes, moving together through a slow chord progression, every note inside the key and scale you choose.
//!
//! An instrument. Nothing sounds until you start it: PLAY (F3), the first pad, a routed note or the Trig jack raises
//! the sky (each star strums in); after that it plays by itself, also when you leave the app, until STOP. What a star
//! is, how the sky moves and how the notes are chosen is in `constellation/engine.rs` and `docs/CONSTELLATION.md`.
//!
//! Controls (eight on the main screen, three more behind the one MORE page that D-pad down reaches after the eighth):
//! SKY (how many stars and how they are linked), KEY, SCALE, MOOD (tension, brightness and voicing spread together),
//! PULSE (tempo and how different the stars' rates are), DENSITY (how many stars play), MOTION (how fast the harmony
//! moves), TONE (glassy to warm). MORE: SPICE (what colour the tension brings), SYNC (free or the device clock) and
//! LEVEL. D-pad up and down pick a row, left and right change it, SELECT puts it back; L1 with D-pad left and right is
//! the second dial and moves MOOD from anywhere. Pads: the bottom two rows play the chord on scale degree 1 to 8, the
//! top two pluck the stars; the stick pushes MOOD (left and right) and PULSE (up and down); the left depth sensor adds
//! stars, the right one adds MOOD.
//!
//! Notes: every note the stars play goes to the app's note output (the patch map's notes cable, or Own sound), and the
//! V/Oct Out, Gate Out and Trig Out follow the LATEST note any star played (last note priority, `note_bus::NoteCv`).
//!
//! Audio thread: no locks, no allocation (the engine is all fixed arrays), every sample finite and inside +-1.

#[path = "constellation/engine.rs"]
pub mod engine;

use super::szyk_kit::{draw_menu, fill, polyline, scene, small, szyk_host_methods, title, Audio, Host, ParamDef, show_percent};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteCv, NoteCvPlan, NoteOut, NoteRoute};
use embedded_graphics::pixelcolor::Rgb565;
use engine::{Role, Sky, KEY_NAMES, MAX_STARS, SCALES, SKYS};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

pub const NAME: &str = "Constellation";
pub const ID: &str = "constellation";

pub const P_SKY: usize = 0;
pub const P_KEY: usize = 1;
pub const P_SCALE: usize = 2;
pub const P_MOOD: usize = 3;
pub const P_PULSE: usize = 4;
pub const P_DENSITY: usize = 5;
pub const P_MOTION: usize = 6;
pub const P_TONE: usize = 7;
pub const P_SPICE: usize = 8;
pub const P_SYNC: usize = 9;
pub const P_LEVEL: usize = 10;
/// Rows on the main screen; the rest are behind MORE.
pub const PRIMARY: usize = 8;

// Modulation inputs besides the standard jacks, in the order they are registered (the old names are kept where the
// control they moved still exists in some form).
const CV_NAMES: [&str; 6] = ["Tension", "Root note", "Tone color", "Voices", "Pulse rate", "Motion"];
const CV_MOOD: usize = 0;
const CV_KEY: usize = 1;
const CV_TONE: usize = 2;
const CV_DENSITY: usize = 3;
const CV_PULSE: usize = 4;
const CV_MOTION: usize = 5;

fn show_key(v: f32) -> String {
    KEY_NAMES[(v as usize).min(11)].to_string()
}

static DEFS: [ParamDef; 11] = [
    ParamDef { label: "Sky", lo: 0.0, hi: 5.0, default: 1.0, step: 1.0, show: |v| engine::SKYS[(v as usize).min(5)].name.to_uppercase() },
    ParamDef { label: "Key", lo: 0.0, hi: 11.0, default: 0.0, step: 1.0, show: show_key },
    ParamDef { label: "Scale", lo: 0.0, hi: 7.0, default: 2.0, step: 1.0, show: |v| SCALES[(v as usize).min(7)].name.to_uppercase() },
    ParamDef { label: "Mood", lo: 0.0, hi: 100.0, default: 40.0, step: 5.0, show: show_percent },
    ParamDef { label: "Pulse", lo: 0.0, hi: 100.0, default: 45.0, step: 5.0, show: show_percent },
    ParamDef { label: "Density", lo: 0.0, hi: 100.0, default: 70.0, step: 5.0, show: show_percent },
    ParamDef { label: "Motion", lo: 0.0, hi: 100.0, default: 35.0, step: 5.0, show: |v| if v < 1.0 { "STILL".into() } else { format!("{v:.0}%") } },
    ParamDef { label: "Tone", lo: 0.0, hi: 100.0, default: 50.0, step: 5.0, show: show_percent },
    ParamDef { label: "Spice", lo: 0.0, hi: 3.0, default: 1.0, step: 1.0, show: |v| engine::SPICE_NAMES[(v as usize).min(3)].to_uppercase() },
    ParamDef { label: "Sync", lo: 0.0, hi: 1.0, default: 0.0, step: 1.0, show: |v| if v > 0.5 { "CLOCK".into() } else { "FREE".into() } },
    ParamDef { label: "Level", lo: 0.0, hi: 150.0, default: 100.0, step: 5.0, show: show_percent },
];

// What the audio thread publishes in `host.scope`.
const S_PULSE: usize = 0; // ..7
const S_NOTE: usize = 7; // ..14
const S_DEG: usize = 14;
const S_POS: usize = 15;
const S_PROG: usize = 16; // ..20
const S_N: usize = 20;
const S_NACT: usize = 21;
const S_ON: usize = 22;
const S_PHASE: usize = 23;
const S_LEVEL: usize = 24;
const S_LEN: usize = 26;

const BG: Rgb565 = Rgb565::new(0, 3, 6);
const TITLE: Rgb565 = Rgb565::new(18, 48, 31);
const DIM: Rgb565 = Rgb565::new(8, 24, 20);

/// What the screen thread tells the audio thread besides the settings.
struct Shared {
    /// The sky is wanted: PLAY, a pad and a note raise it; STOP and PLAY again drop it. Leaving does not.
    on: AtomicBool,
    /// A routed note raised the sky: it plays on while the app is open and goes quiet when the app is left (it does not
    /// keep itself alive like PLAY does). STOP, PANIC and PLAY clear it.
    note_on: AtomicBool,
    /// Pads that went down since the audio thread last looked (a tap shorter than a block is not lost).
    pads: AtomicU32,
}

pub struct ConstellationApp {
    host: Host,
    shared: Arc<Shared>,
    prev_pads: u32,
    note_route: NoteRoute,
    note_out: Option<NoteOut>,
    cv_plan: Option<NoteCvPlan>,
    clock: Arc<crate::clock::Clock>,
    /// The slide (`constellation_slide.rs`, the "Links" look): `create()` sets it, so the older tests stay on the Szyk
    /// panel and its menu.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
}

impl ConstellationApp {
    /// Puts the slide up (see `constellation_slide.rs`).
    pub fn with_slide(mut self) -> Self {
        self.slide = Some(crate::ui_kit::slide_kit::Slide::new(&super::constellation_slide::SPEC));
        self
    }

    /// What the slide's pictures read besides the settings: the stars of the sky (where, how they pulse, whether they
    /// play, which star each follows, its role and note), the four chords, and the state.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let sc = &self.host.scope;
        let p = &self.host.params;
        let on = self.is_on();
        let sounding = sc[S_ON].get() > 0.5;
        let sky = &SKYS[(p.get(P_SKY) as usize).min(SKYS.len() - 1)];
        let scale = (p.get(P_SCALE) as usize).min(SCALES.len() - 1);
        let n = sky.n;
        let n_act = if on || sounding { (sc[S_NACT].get() as usize).clamp(1, n) } else { engine::active_count(n, p.norm(P_DENSITY)) };
        let prog = engine::prog_degrees(scale, p.norm(P_MOOD));
        let deg = if sounding { sc[S_DEG].get().round() } else { prog[0] as f32 };
        let pos = if sounding { (sc[S_POS].get().round() as usize % 4) as f32 } else { 0.0 };
        let stars = &sky.stars[..n];
        let lanes = vec![
            stars.iter().map(|s| s.x).collect(),
            stars.iter().map(|s| s.y).collect(),
            (0..n).map(|i| if on { sc[S_PULSE + i].get().clamp(0.0, 1.0) } else { 0.0 }).collect(),
            (0..n).map(|i| if i < n_act { 1.0 } else { 0.0 }).collect(),
            stars.iter().map(|s| s.from as f32).collect(),
            stars
                .iter()
                .map(|s| match s.role {
                    Role::Anchor => 0.0,
                    Role::Chord => 1.0,
                    Role::Sparkle => 2.0,
                })
                .collect(),
            (0..n).map(|i| if on { sc[S_NOTE + i].get() } else { 0.0 }).collect(),
            prog.iter().map(|d| *d as f32).collect(),
        ];
        let meters = vec![
            ("Running".into(), if on { 1.0 } else { 0.0 }),
            ("Active".into(), n_act as f32),
            ("Deg".into(), deg),
            ("Pos".into(), pos),
            ("Key".into(), self.key_pc() as f32),
            ("Scale".into(), scale as f32),
            ("Phase".into(), sc[S_PHASE].get()),
            ("Level".into(), sc[S_LEVEL].get()),
        ];
        crate::ui_kit::slide_kit::Live { meters, lanes, running: Some(on), ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut crate::ui_kit::slide_kit::ParamsHost(&self.host.params))
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        let mut host = Host::new(NAME, &DEFS, &[], S_LEN, &modbus, &mixer, &bus);
        for n in CV_NAMES {
            host.cvs.push(modbus.register(format!("{NAME}: {n}")));
        }
        let (note_route, out) = NoteRoute::new(None, NAME, ID, true);
        Self {
            host,
            shared: Arc::new(Shared { on: AtomicBool::new(false), note_on: AtomicBool::new(false), pads: AtomicU32::new(0) }),
            prev_pads: 0,
            note_route,
            note_out: Some(out),
            cv_plan: None,
            clock: crate::clock::Clock::shared(),
            slide: None,
        }
    }

    /// Lets the sky play other apps (see note_bus.rs).
    pub fn with_notes(mut self, bus: Option<Arc<NoteBus>>) -> Self {
        let (route, out) = NoteRoute::new(bus, NAME, ID, true);
        self.note_route = route;
        self.note_out = Some(out);
        self
    }

    /// V/Oct Out, Gate Out and Trig Out.
    pub fn with_cv(mut self, plan: NoteCvPlan) -> Self {
        self.cv_plan = Some(plan);
        self
    }

    pub fn with_clock(mut self, clock: Arc<crate::clock::Clock>) -> Self {
        self.clock = clock;
        self
    }

    pub fn params(&self) -> &Arc<super::szyk_kit::Params> {
        &self.host.params
    }

    pub fn is_on(&self) -> bool {
        self.shared.on.load(Ordering::Relaxed) || self.shared.note_on.load(Ordering::Relaxed)
    }

    /// The pixel screen and the tests set a whole sky in one go (the eight main settings, in the units of the rows).
    #[allow(clippy::too_many_arguments)]
    pub fn set_sky(&mut self, sky: f32, key: f32, scale: f32, mood: f32, pulse: f32, density: f32, motion: f32, tone: f32) {
        let p = &self.host.params;
        for (i, v) in [sky, key, scale, mood, pulse, density, motion, tone].into_iter().enumerate() {
            p.set(i, v);
        }
    }

    fn key_pc(&self) -> usize {
        (self.host.params.get(P_KEY) as usize).min(11)
    }

    fn panel(&mut self) -> crate::app::SzykExtra {
        let sc = &self.host.scope;
        let p = &self.host.params;
        let on = self.shared.on.load(Ordering::Relaxed) || self.shared.note_on.load(Ordering::Relaxed);
        let sky = &SKYS[(p.get(P_SKY) as usize).min(SKYS.len() - 1)];
        let scale = (p.get(P_SCALE) as usize).min(SCALES.len() - 1);
        let n = sky.n;
        let n_act = if on || sc[S_ON].get() > 0.5 { (sc[S_NACT].get() as usize).clamp(1, n) } else { engine::active_count(n, p.norm(P_DENSITY)) };
        let key = self.key_pc();
        let deg = if sc[S_ON].get() > 0.5 { sc[S_DEG].get().round() as i32 } else { engine::prog_degrees(scale, p.norm(P_MOOD))[0] };
        let pos = if sc[S_ON].get() > 0.5 { sc[S_POS].get().round() as usize % 4 } else { 0 };
        let prog = engine::prog_degrees(scale, p.norm(P_MOOD));
        // Per star: x, y, pulse, role, playing, spare.
        let mut values: Vec<f32> = Vec::with_capacity(MAX_STARS * 6 + 16);
        let mut pads = [0.0f32; 16];
        let mut chain: Vec<(f32, f32)> = Vec::new();
        let mut links = String::new();
        for i in 0..MAX_STARS {
            if i < n {
                let s = &sky.stars[i];
                let pulse = if on { sc[S_PULSE + i].get().clamp(0.0, 1.0) } else { 0.0 };
                let role = match s.role {
                    Role::Anchor => 0.0,
                    Role::Chord => 1.0,
                    Role::Sparkle => 2.0,
                };
                values.extend([s.x * 520.0, s.y * 352.0, pulse, role, if i < n_act { 1.0 } else { 0.0 }, 0.0]);
                chain.push((s.x * 520.0, s.y * 352.0));
                if s.from >= 0 {
                    let f = &sky.stars[s.from as usize];
                    links.push_str(&polyline([(f.x * 520.0, f.y * 352.0), (s.x * 520.0, s.y * 352.0)].into_iter()));
                }
                // Pads 9 to 16 (ranks 8..15) pluck the stars.
                if i < 8 {
                    pads[crate::pad_order::pad_of(8 + i)] = pulse;
                }
            } else {
                values.extend([0.0; 6]);
            }
        }
        // The chord's own pad (ranks 0..7) is lit.
        for r in 0..8usize {
            pads[crate::pad_order::pad_of(r)] = if (r as i32) % SCALES[scale].n as i32 == deg { 1.0 } else { 0.0 };
        }
        // The figure: the stars joined in order of register, faint.
        let figure = polyline(chain.into_iter());
        let rows = p.rows();
        let page = if self.host.row >= PRIMARY { 1usize } else { 0 };
        let (from, to) = if page == 0 { (0, PRIMARY) } else { (PRIMARY, rows.len()) };
        let mut labels: Vec<String> = vec![String::new(), format!("{}  {}", KEY_NAMES[key], SCALES[scale].name.to_uppercase()), engine::chord_label(key, scale, deg), String::new()];
        for d in prog {
            labels.push(engine::chord_label(key, scale, d));
        }
        let mut norms = [0.0f32; PRIMARY];
        for slot in 0..PRIMARY {
            let r = from + slot;
            if r < to {
                labels.push(rows[r].0.to_uppercase());
                labels.push(rows[r].1.clone());
                norms[slot] = p.norm(r);
            } else {
                labels.push(String::new());
                labels.push(String::new());
            }
        }
        labels.push(if page == 0 { "\u{2193} MORE".into() } else { "\u{2191} BACK".into() });
        labels[3] = if !on { "PRESS A PAD OR PLAY".into() } else { format!("{} OF {} STARS", n_act, n) };
        values.extend([n as f32, pos as f32, if on { 1.0 } else { 0.0 }, sc[S_PHASE].get(), page as f32, (self.host.row - from.min(self.host.row)) as f32]);
        values.extend(norms);
        let level = sc[S_LEVEL].get().min(1.0);
        let status = if on { "SOUNDING" } else { "SILENT" };
        let mut extra = scene(
            22,
            "CONSTELLATION",
            &format!("HARMONIC CLOUD \u{B7} {} \u{B7} {} STARS", sky.name.to_uppercase(), n),
            status,
            on,
            level,
            (0..4).map(|i| self.host.params.dial(i, false)).collect(),
            [figure, links, String::new(), String::new()],
            pads,
            values,
            "",
            "PADS chord / stars   \u{2191}\u{2193} PICK   \u{25C0}\u{25B6} CHANGE   L1+\u{25C0}\u{25B6} MOOD   R1 MENU",
        );
        extra.labels = labels;
        extra
    }
}

impl App for ConstellationApp {
    szyk_host_methods!();

    crate::slide_app_hooks!();

    fn running(&self) -> Option<bool> {
        Some(self.shared.on.load(Ordering::Relaxed) || self.shared.note_on.load(Ordering::Relaxed))
    }
    fn toggle_running(&mut self) {
        let now = self.shared.on.load(Ordering::Relaxed) || self.shared.note_on.load(Ordering::Relaxed);
        self.shared.on.store(!now, Ordering::Relaxed);
        self.shared.note_on.store(false, Ordering::Relaxed);
    }
    // It plays by itself once started, also when you leave the app (STOP, PANIC and the MIXER hold end it).
    fn self_running(&self) -> bool {
        self.shared.on.load(Ordering::Relaxed)
    }
    fn silence(&mut self) {
        self.shared.on.store(false, Ordering::Relaxed);
        self.shared.note_on.store(false, Ordering::Relaxed);
    }
    fn tick(&mut self, input: &Input) {
        // A pad that went down starts the sky (if it is not up); the audio thread reads the mask.
        let mask = input.grid.iter().enumerate().fold(0u32, |m, (i, d)| m | ((*d as u32) << i));
        let fresh = if self.host.menu { 0 } else { mask & !self.prev_pads };
        self.prev_pads = mask;
        if fresh != 0 {
            self.shared.pads.fetch_or(fresh, Ordering::Relaxed);
            self.shared.on.store(true, Ordering::Relaxed);
        }
        // With the slide up it takes the platter, K1, K2, R1 and the D-pad (L1 is its fine touch).
        if let Some(mut s) = self.slide.take() {
            self.host.tick_slide(input, [P_MOOD, P_SKY], &mut s);
            self.slide = Some(s);
            return;
        }
        // L1 with D-pad left and right is the second dial: MOOD from anywhere.
        let mut inp = input.clone();
        if input.shoulders[0] {
            let lr = if input.nav_x != 0 { input.nav_x } else { input.knob2 };
            let d = lr + input.knob1;
            if d != 0 {
                self.host.params.nudge(P_MOOD, d);
            }
            inp.nav_x = 0;
            inp.knob1 = 0;
            inp.knob2 = 0;
        }
        self.host.tick(&inp, [P_MOOD, P_SKY]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if self.host.menu {
            return SlintExtra::None;
        }
        let panel = self.panel();
        SlintExtra::Szyk(self.host.dress(panel))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let sky = &SKYS[(self.host.params.get(P_SKY) as usize).min(SKYS.len() - 1)];
        for (i, s) in sky.stars.iter().enumerate().take(sky.n) {
            let pulse = self.host.scope[S_PULSE + i].get().clamp(0.0, 1.0);
            let (x, y) = ((s.x * WIDTH as f32) as i32, (s.y * HEIGHT as f32) as i32);
            let r = 3 + (pulse * 5.0) as u32;
            fill(fb, x - r as i32, y - r as i32, 2 * r, 2 * r, super::szyk_kit::shade(Rgb565::new(2, 8, 12), TITLE, pulse));
        }
        small(fb, "Pads: chord and stars   Up / down: pick   Left / right: change   R1: menu", 20, 328, DIM);
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let notes = self.note_out.take().unwrap_or_else(NoteOut::detached);
        let cv = self.cv_plan.as_ref().and_then(|plan| plan.follow(vec![notes.tap_handle()]));
        Some(Box::new(SkyProcessor { audio: self.host.audio(), sky: Sky::new(48_000.0, 7), shared: Arc::clone(&self.shared), notes, cv, clock: Arc::clone(&self.clock), rate: 48_000.0 }))
    }
}

struct SkyProcessor {
    audio: Audio,
    sky: Sky,
    shared: Arc<Shared>,
    notes: NoteOut,
    cv: Option<NoteCv>,
    clock: Arc<crate::clock::Clock>,
    rate: f32,
}

impl AudioProcessor for SkyProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if sample_rate.is_finite() && sample_rate >= 8000.0 && sample_rate != self.rate {
            self.sky.set_rate(sample_rate);
            self.rate = sample_rate;
        }
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        let c = self.audio.controls((P_MOOD, Some(CV_MOOD)), (P_PULSE, Some(CV_PULSE)));
        let p = Arc::clone(&self.audio.params);
        // The key (the V/Oct jack moves it in whole semitones, a CV on Root note sweeps it).
        let kn = self.audio.effective(P_KEY, 0.0, Some(CV_KEY));
        let key_idx = (kn * 11.0 + 0.5) as u8;
        let shift = self.audio.transpose().round() as i32;
        let moved = key_idx as i32 + shift;
        let key = moved.rem_euclid(12) as u8;
        let octave = moved.div_euclid(12).clamp(-4, 4) as i8;
        let density = (self.audio.effective(P_DENSITY, 0.0, Some(CV_DENSITY)) + 0.5 * c.hands[0]).clamp(0.0, 1.0);
        let mood = ((c.joy_x + 1.0) * 0.5 + 0.4 * c.hands[1]).clamp(0.0, 1.0);
        let snap = self.clock.snap();
        {
            let d = &mut self.sky.d;
            d.sky = p.get(P_SKY) as u8;
            d.key = key;
            d.octave = octave;
            d.scale = p.get(P_SCALE) as u8;
            d.mood = mood;
            d.pulse = ((c.joy_y + 1.0) * 0.5).clamp(0.0, 1.0);
            d.density = density;
            d.motion = self.audio.effective(P_MOTION, 0.0, Some(CV_MOTION));
            d.tone = self.audio.effective(P_TONE, 0.0, Some(CV_TONE));
            d.spice = p.get(P_SPICE) as u8;
            d.clock_sync = p.get(P_SYNC) > 0.5;
            d.ext_bpm = snap.bpm;
            d.ext_beat = snap.beat;
            d.ext_running = snap.running;
            d.level = p.get(P_LEVEL) / 100.0;
        }
        // A routed note (or the Trig jack) names the chord and raises the sky.
        let mut note = None;
        self.audio.key_edges(48 + key_idx, |n, v| {
            if v > 0 {
                note = Some(n);
            }
        });
        if note.is_some() {
            self.shared.note_on.store(true, Ordering::Relaxed);
        }
        let want = self.shared.on.load(Ordering::Relaxed) || self.shared.note_on.load(Ordering::Relaxed);
        if want && !self.sky.is_on() {
            self.sky.start();
        } else if !want && self.sky.is_on() {
            self.sky.stop();
        }
        if let Some(n) = note {
            let deg = self.sky.degree_of(n);
            self.sky.jump_root(deg);
        }
        let pads = self.shared.pads.swap(0, Ordering::Relaxed);
        if pads != 0 {
            for pad in 0..16usize {
                if pads >> pad & 1 == 1 {
                    let rank = crate::pad_order::rank(pad);
                    if rank < 8 {
                        self.sky.jump_root(rank as i32);
                    } else {
                        self.sky.pluck(rank - 8);
                    }
                }
            }
        }
        self.sky.play_internal = self.notes.internal();
        if self.sky.is_idle() {
            buffer.fill(0.0);
            self.sky.n_events = 0;
        } else {
            self.sky.render(buffer, channels);
        }
        // Every note goes out: to another app, or (own sound / nothing) to the CV outputs only.
        for e in &self.sky.events[..self.sky.n_events] {
            if self.notes.external() {
                self.notes.trigger(e.note, e.vel, e.gate);
            } else {
                self.notes.mirror_trigger(e.note, e.vel, e.gate);
            }
        }
        if self.sky.is_on() {
            self.notes.advance(frames as u32);
        } else {
            self.notes.all_off();
        }
        if let Some(cv) = self.cv.as_mut() {
            cv.process(frames, self.rate);
        }
        let s = &self.audio.scope;
        let v = &self.sky.view;
        for i in 0..MAX_STARS {
            s[S_PULSE + i].set(v.pulse[i]);
            s[S_NOTE + i].set(v.note[i] as f32);
        }
        s[S_DEG].set(v.chord_deg as f32);
        s[S_POS].set(v.prog_pos as f32);
        for i in 0..4 {
            s[S_PROG + i].set(v.prog[i] as f32);
        }
        s[S_N].set(v.n as f32);
        s[S_NACT].set(v.n_active as f32);
        s[S_ON].set(if v.on { 1.0 } else { 0.0 });
        s[S_PHASE].set(v.beat_phase);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<ModBus> = ctx.get();
    let plan = NoteCvPlan::declare(&modbus, ID, NAME);
    Box::new(ConstellationApp::new(modbus, ctx.get(), ctx.get()).with_notes(ctx.try_get()).with_cv(plan).with_slide())
}

/// A fresh app with its slide up, for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> ConstellationApp {
    ConstellationApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new())).with_slide()
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    DEFS[i].label
}

#[cfg(test)]
#[path = "constellation/tests.rs"]
mod tests;
