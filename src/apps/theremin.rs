//! Theremin: the two depth sensors played as a theremin. The pitch hand (right by default) sets the pitch, the
//! control hand (left) sets the volume, the filter, or both. On the device these are the two time-of-flight sensors;
//! in the simulator they are the sensor strips of the frame, the O and P keys, or the two hands drawn on this app's
//! screen, which a mouse can drag (a hand stays where it is dropped; drag it below the bottom to take it away).
//!
//! * Pitch: the hand's closeness (0 = no hand, 1 = touching) runs linearly in semitones from the Low note over a
//!   Range of 1 to 5 octaves, which is how a theremin spaces its notes (equal steps in pitch, not in Hz). Scale snaps
//!   the pitch to the notes of one of the 16 scales on a Root, with a little hysteresis so a wavering hand does not
//!   chatter between two notes. Glide is a one-pole slide in pitch: slow, it is a portamento between the notes of a
//!   scale; short, it smooths a free pitch. Vibrato fades in after a note starts, as a player's does; the stick's up
//!   and down add depth and left and right bend by two semitones, as does a MIDI bender.
//! * Voices: Sine (a near-pure sine with the faint 2nd and 3rd harmonics of the real instrument), Vocal (a band-limited
//!   buzz through three vowel formants; in the Filter and Both modes the control hand morphs the vowel A-E-I-O-U),
//!   String (two detuned band-limited saws through violin-body resonances: a bowed timbre, not a physical model), Glass
//!   (the flexural modes of a ring, f(n) ~ n(n^2-1)/sqrt(n^2+1), n = 2..5, in two slightly detuned sets for the shimmer).
//! * Pads play the scale (the lowest held pad) with the volume wide open, for the simulator without sensors.
//! * Jacks: V/Oct (pitch CV: transposes the hand, or sets the pitch when no hand is over the sensor), Trig (a gate
//!   that sounds the voice without a hand), Level, Vibrato (adds depth); out: V/Oct Out (continuous, held after the
//!   hand leaves), Gate Out, Trig Out, Volume Out, Pitch Hand and Control Hand (the raw sensors as CVs). The notes it
//!   plays also go to any instrument: the Plays row.
//!
//! Audio thread: atomics, locals and `try_lock`s only; the voice state is preallocated.

use crate::app::{App, Input, Param, RowShape, SlintExtra};
use crate::apps::kids_kit::{self as kit, Size2};
use crate::apps::voice_kit::{coef_for, publish, slew, vowel_formants, Coef, Formants, Hiss, Tpt, VOWELS};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, BUS_FRAMES};
use crate::display::{FrameBuffer, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::{jack, ModBus, ModuleJacks, VOCT_SEMITONES_PER_UNIT};
use crate::app::music_scales::{self, ROOT_NAMES, SCALE_TYPES};
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::util::AtomicF32;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

pub const NAME: &str = "Theremin";
pub const ID: &str = "theremin";
/// A hand closer than this counts as present (the depth sensors read 0 with nothing over them).
const FLOOR: f32 = 0.02;
const TRIG_SECONDS: f32 = 0.015;

const VOICES: [&str; 4] = ["Sine", "Vocal", "String", "Glass"];
const HANDS: [&str; 2] = ["Right", "Left"];
const CONTROLS: [&str; 3] = ["Volume", "Filter", "Both"];
const GLIDES_MS: [f32; 10] = [0.0, 5.0, 10.0, 20.0, 40.0, 80.0, 150.0, 250.0, 400.0, 700.0];
/// Ring-mode ratios n(n^2-1)/sqrt(n^2+1) for n = 2..5, normalised to the first.
const GLASS_RATIO: [f32; 4] = [1.0, 2.8284, 5.4233, 8.7706];
const GLASS_AMP: [f32; 4] = [1.0, 0.35, 0.14, 0.06];

struct Def {
    label: &'static str,
    min: i32,
    max: i32,
    default: i32,
    /// An enumeration wraps round; a number stops at its ends.
    wrap: bool,
}

const P_VOICE: usize = 0;
const P_VOWEL: usize = 1;
const P_PITCH_HAND: usize = 2;
const P_CONTROL: usize = 3;
const P_LOW: usize = 4;
const P_RANGE: usize = 5;
const P_SCALE: usize = 6;
const P_ROOT: usize = 7;
const P_GLIDE: usize = 8;
const P_VIB_RATE: usize = 9;
const P_VIB_DEPTH: usize = 10;
const NP: usize = 11;

const DEFS: [Def; NP] = [
    Def { label: "Voice", min: 0, max: 3, default: 0, wrap: true },
    Def { label: "Vowel", min: 0, max: 4, default: 0, wrap: true },
    Def { label: "Pitch hand", min: 0, max: 1, default: 0, wrap: true },
    Def { label: "Control hand", min: 0, max: 2, default: 0, wrap: true },
    Def { label: "Low note", min: 24, max: 72, default: 48, wrap: false },
    Def { label: "Range", min: 1, max: 5, default: 3, wrap: false },
    // Opens on the major pentatonic (7) so a first wave of the hand lands on notes that fit; 0 is free pitch.
    Def { label: "Scale", min: 0, max: 16, default: 7, wrap: true },
    Def { label: "Root", min: 0, max: 11, default: 0, wrap: true },
    Def { label: "Glide", min: 0, max: 9, default: 2, wrap: false },
    Def { label: "Vibrato rate", min: 4, max: 18, default: 11, wrap: false },
    Def { label: "Vibrato depth", min: 0, max: 20, default: 5, wrap: false },
];

fn scale_name(v: i32) -> String {
    if v <= 0 { "Free".into() } else { SCALE_TYPES[(v as usize - 1) % SCALE_TYPES.len()].0.to_string() }
}

/// What the screen shows, written by the audio thread.
struct Shown {
    /// Glided pitch in MIDI notes, bend and vibrato included.
    pitch: AtomicF32,
    amp: AtomicF32,
    filter: AtomicF32,
    gate: AtomicBool,
}

struct Params {
    v: [AtomicI32; NP],
    /// Hands dragged with the mouse (they stay where they are dropped).
    vhand: [AtomicF32; 2],
    /// Hands as the voice hears them: the sensors and the mouse, whichever is nearer.
    hands: [AtomicF32; 2],
    /// The note of the lowest held pad, or -1.
    pad: AtomicI32,
    stick: [AtomicF32; 2],
    bend: AtomicF32,
    shown: Shown,
}

impl Params {
    fn get(&self, i: usize) -> i32 {
        self.v[i].load(Ordering::Relaxed)
    }
    fn set(&self, i: usize, value: i32) {
        self.v[i].store(value.clamp(DEFS[i].min, DEFS[i].max), Ordering::Relaxed);
    }
    fn nudge(&self, i: usize, d: i32) {
        let (def, now) = (&DEFS[i], self.get(i));
        let next = if def.wrap { (now - def.min + d).rem_euclid(def.max - def.min + 1) + def.min } else { (now + d).clamp(def.min, def.max) };
        self.v[i].store(next, Ordering::Relaxed);
    }
    fn show(&self, i: usize) -> String {
        let v = self.get(i);
        match i {
            P_VOICE => VOICES[v as usize % 4].into(),
            P_VOWEL => VOWELS[v as usize % 5].0.into(),
            P_PITCH_HAND => HANDS[v as usize % 2].into(),
            P_CONTROL => CONTROLS[v as usize % 3].into(),
            P_LOW => crate::util::note_name(v),
            P_RANGE => format!("{v} oct"),
            P_SCALE => scale_name(v),
            P_ROOT => ROOT_NAMES[v as usize % 12].into(),
            P_GLIDE => format!("{:.0} ms", GLIDES_MS[v as usize % 10]),
            P_VIB_RATE => format!("{:.1} Hz", v as f32 / 2.0),
            _ => format!("{} ct", v * 5),
        }
    }
    fn norm(&self, i: usize) -> f32 {
        (self.get(i) - DEFS[i].min) as f32 / (DEFS[i].max - DEFS[i].min) as f32
    }
    fn shape(&self, i: usize) -> RowShape {
        let d = &DEFS[i];
        match i {
            P_VOICE | P_VOWEL | P_PITCH_HAND | P_CONTROL | P_SCALE | P_ROOT | P_GLIDE => RowShape::choice((self.get(i) - d.min) as usize, (d.max - d.min + 1) as usize),
            _ => RowShape::slider(self.get(i) as f32, d.min as f32, d.max as f32),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Row {
    P(usize),
    Plays,
    Inst(usize),
}

pub struct ThereminApp {
    song: crate::song_key::Link,
    p: Arc<Params>,
    modbus: Arc<ModBus>,
    mixer_gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    vib_cv: Arc<AtomicF32>,
    jacks: ModuleJacks,
    bus_out: Arc<Mutex<Vec<f32>>>,
    src: [usize; 6],
    route: NoteRoute,
    out: Option<NoteOut>,
    menu: bool,
    row: usize,
    /// The hand the mouse holds, if any.
    grab: Option<usize>,
    taken: bool,
    /// Whether the hands (sensors, pads, on-screen hands) are being listened to: false while MIDI is disarmed.
    armed: bool,
    /// The slide (`slide_kit`).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
}

/// The slide's view of the settings.
struct ThHost<'a>(&'a Params);

impl crate::app::play_kit::PlayHost for ThHost<'_> {
    fn kit_control_count(&self) -> usize {
        NP
    }
    fn kit_label(&self, i: usize) -> String {
        DEFS[i.min(NP - 1)].label.into()
    }
    fn kit_value(&self, i: usize) -> String {
        self.0.show(i.min(NP - 1))
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        (i < NP).then(|| self.0.norm(i))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        matches!(i, P_VOICE | P_VOWEL | P_PITCH_HAND | P_CONTROL | P_SCALE | P_ROOT | P_GLIDE)
    }
    fn kit_steps(&self, i: usize) -> usize {
        DEFS.get(i).map_or(0, |d| (d.max - d.min + 1) as usize)
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        if i < NP && delta != 0 {
            self.0.nudge(i, delta.signum());
        }
    }
    fn kit_reset(&mut self, i: usize) {
        if i < NP {
            self.0.set(i, DEFS[i].default);
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        if i < NP {
            let d = &DEFS[i];
            self.0.set(i, d.min + (v.clamp(0.0, 1.0) * (d.max - d.min) as f32).round() as i32);
        }
    }
}

impl ThereminApp {
    /// What the slide's pictures read besides the settings: the sounding pitch, level and gate, and the two hands.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let p = &self.p;
        let pitch_idx = if p.get(P_PITCH_HAND) == 0 { 1 } else { 0 };
        let meters = vec![
            ("pitch".into(), p.shown.pitch.get()),
            ("amp".into(), p.shown.amp.get()),
            ("gate".into(), p.shown.gate.load(Ordering::Relaxed) as u8 as f32),
            ("handp".into(), p.hands[pitch_idx].get()),
            ("handc".into(), p.hands[1 - pitch_idx].get()),
            ("filter".into(), p.shown.filter.get()),
        ];
        crate::ui_kit::slide_kit::Live { meters, ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut ThHost(&self.p))
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, notes: Option<Arc<NoteBus>>) -> Self {
        let bus_out = bus.register(NAME);
        let mixer_gain = mixer.register(NAME, &modbus);
        let jacks = ModuleJacks::register(&modbus, NAME, jack::ALL);
        let vib_cv = modbus.register("Theremin: Vibrato");
        let names = ["V/Oct Out", "Gate Out", "Trig Out", "Volume Out", "Pitch Hand", "Control Hand"];
        let src = std::array::from_fn(|i| modbus.declare_source(ID, &format!("{NAME}: {}", names[i])).unwrap_or(usize::MAX));
        let (route, out) = NoteRoute::new(notes, NAME, ID, true);
        let p = Params {
            v: std::array::from_fn(|i| AtomicI32::new(DEFS[i].default)),
            vhand: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            hands: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            pad: AtomicI32::new(-1),
            stick: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            bend: AtomicF32::new(0.0),
            shown: Shown { pitch: AtomicF32::new(60.0), amp: AtomicF32::new(0.0), filter: AtomicF32::new(1.0), gate: AtomicBool::new(false) },
        };
        ThereminApp { song: crate::song_key::Link::new(), p: Arc::new(p), modbus, mixer_gain, vib_cv, jacks, bus_out, src, route, out: Some(out), menu: false, row: 0, grab: None, taken: false, armed: true, slide: Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC)) }
    }

    fn rows(&self) -> Vec<Row> {
        // Plays comes first, with the instrument's own settings listed under it (the menu rule for note sources).
        let mut rows = vec![Row::Plays];
        rows.extend((0..self.route.settings().len()).map(Row::Inst));
        rows.extend((0..NP).map(Row::P));
        rows
    }
    fn label(&self, r: Row) -> String {
        match r {
            Row::P(i) => DEFS[i].label.into(),
            Row::Plays => "Plays".into(),
            Row::Inst(i) => format!("  {}", self.route.settings().get(i).map_or(String::new(), |s| s.label.clone())),
        }
    }
    fn value(&self, r: Row) -> String {
        match r {
            Row::P(i) => self.p.show(i),
            Row::Plays => self.route.label(),
            Row::Inst(i) => self.route.settings().get(i).map_or(String::new(), |s| s.value.clone()),
        }
    }
    fn edit(&mut self, r: Row, d: i32) {
        match r {
            Row::P(i) => self.p.nudge(i, d),
            Row::Plays => self.route.step(d),
            Row::Inst(i) => self.route.adjust(i, d),
        }
    }

    /// Lets go of every hand source so nothing keeps sounding after the app stops being listened to.
    fn release_hands(&mut self) {
        self.grab = None;
        for h in 0..2 {
            self.p.vhand[h].set(0.0);
            self.p.hands[h].set(0.0);
        }
        self.p.pad.store(-1, Ordering::Relaxed);
    }

    /// The pitch (MIDI note) of pad `pad` on the current scale: the lowest pad is the Low note's first scale note.
    fn pad_note(&self, pad: usize) -> i32 {
        let rank = crate::pad_order::rank(pad);
        let (low, scale, root) = (self.p.get(P_LOW), self.p.get(P_SCALE), self.p.get(P_ROOT));
        if scale <= 0 {
            return low + rank as i32;
        }
        let base = low + (root - low).rem_euclid(12);
        base + music_scales::degree(scale as usize - 1, rank)
    }

    /// The play view: a night sky, and two orbs on rainbow ribbons that grow as the hands come close. The ribbon's
    /// length, the orb's place and glow, the note on its keyboard of candy colours and the two bars are all the live state.
    fn screen(&self, fb: &mut FrameBuffer) {
        let p = &self.p;
        let (top, bot) = (kit::rgb(18, 10, 56), kit::rgb(66, 24, 104));
        let (panel, ink, dim) = (kit::rgb(40, 30, 88), kit::rgb(150, 230, 255), kit::rgb(176, 168, 220));
        let hot = kit::rgb(255, 214, 120);
        // Sky: a vertical blend in bands, with a few fixed stars.
        for band in 0..60 {
            kit::rect(fb, 0, band * 6, WIDTH as i32, 6, kit::blend(top, bot, band as f32 / 59.0));
        }
        for i in 0..46 {
            let (sx, sy) = ((i * 97 + 31) % 631 + 4, (i * 61 + 17) % 250 + 4);
            kit::rect(fb, sx, sy, 1 + (i % 3 == 0) as i32, 1 + (i % 3 == 0) as i32, kit::blend(top, kit::WHITE, 0.35 + 0.1 * (i % 5) as f32));
        }
        kit::text(fb, "THEREMIN", 12, 7, Size2::Medium, kit::WHITE, -1);
        // Armed / disarmed, always visible: a lit green pill while the hands play, a red one while MIDI is disarmed.
        let (badge, fill) = if self.armed { ("ARMED", kit::rgb(70, 230, 120)) } else { ("DISARMED", kit::rgb(255, 96, 96)) };
        let bw = kit::text_width(badge, Size2::Small) + 20;
        kit::round_rect(fb, 150, 5, bw, 22, 11, fill);
        kit::text(fb, badge, 150 + bw / 2, 10, Size2::Small, kit::BLACK, 0);
        let (voice, scale) = (p.show(P_VOICE), p.show(P_SCALE));
        kit::text(fb, &format!("{voice}  /  {scale}  /  {}", p.show(P_CONTROL)), WIDTH as i32 - 12, 10, Size2::Small, dim, 1);
        let pitch_idx = if p.get(P_PITCH_HAND) == 0 { 1 } else { 0 };
        for h in 0..2 {
            let is_pitch = h == pitch_idx;
            let x = if h == 1 { COL_R } else { COL_L };
            let v = p.hands[h].get();
            let present = v > FLOOR;
            let orb = if is_pitch { hot } else { kit::rgb(255, 120, 200) };
            // The ribbon: seven colour strips from the sensor to the orb, as long as the hand is near.
            let y = hand_y(v);
            for strip in 0..7usize {
                let c = kit::blend(panel, kit::rainbow(strip), if present { 0.95 } else { 0.16 });
                kit::rect(fb, x - 14 + strip as i32 * 4, COL_TOP, 4, (y - COL_TOP).max(2), c);
            }
            // The sensor: a little moon dish with rings that brighten as the hand comes close.
            for k in 1..=3 {
                let c = kit::blend(panel, orb, if present { v * (1.0 - k as f32 * 0.22) } else { 0.12 });
                kit::ring(fb, x, COL_TOP - 4, 8 + k * 7, 2, c);
            }
            kit::circle(fb, x, COL_TOP - 4, 6, orb);
            if is_pitch {
                self.ticks(fb, x, dim);
            }
            // The orb: a halo of fading rings round a bright core and a small highlight.
            let glow = if present { 0.2 + 0.5 * v } else { 0.06 };
            for k in (1..=5).rev() {
                kit::circle(fb, x, y, 14 + k * 6, kit::blend(kit::blend(top, bot, y as f32 / 360.0), orb, glow * (6 - k) as f32 / 6.0));
            }
            kit::circle(fb, x, y, 15, if present { orb } else { kit::blend(panel, orb, 0.4) });
            kit::circle(fb, x - 5, y - 5, 4, kit::blend(orb, kit::WHITE, 0.8));
            kit::text(fb, if is_pitch { "PITCH" } else { "CONTROL" }, x, COL_BOTTOM + 8, Size2::Small, orb, 0);
            kit::text(fb, &if present { format!("{:.0}%", v * 100.0) } else { "no hand".into() }, x, COL_BOTTOM + 22, Size2::Small, dim, 0);
        }
        let live = p.shown.gate.load(Ordering::Relaxed);
        let pitch = p.shown.pitch.get();
        let note = pitch.round() as i32;
        if live {
            kit::text(fb, &crate::util::note_name(note), 320, 38, Size2::Huge, kit::WHITE, 0);
            let cents = (pitch - note as f32) * 100.0;
            let hz = 440.0 * 2f32.powf((pitch - 69.0) / 12.0);
            kit::text(fb, &format!("{cents:+.0} ct   {hz:.1} Hz"), 320, 108, Size2::Small, ink, 0);
        } else {
            kit::text(fb, "--", 320, 38, Size2::Huge, kit::blend(top, dim, 0.6), 0);
            let hint = if self.armed { "bring both hands over the sensors" } else { "DISARMED: hands are ignored. Press F2 (MIDI ARM) to play" };
            kit::text(fb, hint, 320, 108, Size2::Small, if self.armed { dim } else { kit::rgb(255, 150, 150) }, 0);
        }
        // The keyboard of the range: every note a candy colour of its own, the scale's notes bright, the sounding note white.
        let (low, span) = (p.get(P_LOW), p.get(P_RANGE) * 12);
        let (x0, x1, ky) = (130, 510, 142);
        let w = (x1 - x0) as f32 / (span + 1) as f32;
        for s in 0..=span {
            let n = low + s;
            let black = matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            let in_scale = scale_has(p.get(P_SCALE), p.get(P_ROOT), n);
            let now = live && n == note;
            let hue = kit::rainbow((n.rem_euclid(12) as usize * 7) / 12);
            let base = if black { kit::rgb(54, 46, 104) } else { kit::rgb(84, 76, 140) };
            let c = if now { kit::WHITE } else if in_scale { kit::blend(base, hue, if black { 0.7 } else { 0.9 }) } else { base };
            let x = x0 + (s as f32 * w) as i32;
            kit::round_rect(fb, x, ky, (w as i32 - 1).max(1), if black { 34 } else { 52 }, 2, c);
            if n.rem_euclid(12) == 0 {
                kit::text(fb, &crate::util::note_name(n), x, ky + 56, Size2::Small, dim, -1);
            }
        }
        for (k, (label, v, c)) in [("VOLUME", p.shown.amp.get(), kit::rgb(120, 230, 255)), ("FILTER", p.shown.filter.get(), hot)].into_iter().enumerate() {
            let y = 236 + k as i32 * 30;
            kit::text(fb, label, 130, y + 2, Size2::Small, dim, -1);
            kit::round_rect(fb, 200, y, 310, 16, 8, panel);
            kit::round_rect(fb, 200, y, ((310.0 * v.clamp(0.0, 1.0)) as i32).max(16), 16, 8, c);
        }
        kit::footer(fb, "O + P KEYS OR DRAG BOTH HANDS  -  PADS PLAY THE SCALE  -  STICK BENDS  -  R1 MENU", panel, dim);
    }

    /// Note ticks beside the pitch hand's column, the scale's notes long.
    fn ticks(&self, fb: &mut FrameBuffer, x: i32, dim: embedded_graphics::pixelcolor::Rgb565) {
        let (low, span) = (self.p.get(P_LOW), self.p.get(P_RANGE) * 12);
        for s in 0..=span {
            let n = low + s;
            let y = hand_y(FLOOR + (1.0 - FLOOR) * s as f32 / span as f32);
            let len = if n.rem_euclid(12) == 0 { 14 } else if scale_has(self.p.get(P_SCALE), self.p.get(P_ROOT), n) { 8 } else { 4 };
            kit::rect(fb, x - 6 - len - 8, y, len, 1, dim);
        }
    }
}

const COL_L: i32 = 56;
const COL_R: i32 = 584;
const COL_TOP: i32 = 54;
const COL_BOTTOM: i32 = 296;

/// Where a hand of closeness `v` sits in its column (top = touching the sensor).
fn hand_y(v: f32) -> i32 {
    let t = ((v - FLOOR) / (1.0 - FLOOR)).clamp(0.0, 1.0);
    COL_BOTTOM - (t * (COL_BOTTOM - COL_TOP - 20) as f32) as i32 - if v > FLOOR { 12 } else { 0 }
}

/// The closeness a pointer at screen row `y` means (0 below the bottom: the hand is taken away).
fn closeness_at(y: f32) -> f32 {
    if y >= (COL_BOTTOM - 6) as f32 {
        return 0.0;
    }
    let t = ((COL_BOTTOM - 12) as f32 - y) / (COL_BOTTOM - COL_TOP - 20) as f32;
    (FLOOR + t.clamp(0.0, 1.0) * (1.0 - FLOOR)).clamp(FLOOR * 1.5, 1.0)
}

fn scale_has(scale: i32, root: i32, note: i32) -> bool {
    scale <= 0 || music_scales::intervals(scale as usize - 1).contains(&(note - root).rem_euclid(12))
}

/// The nearest note of the scale to `semis`, staying on `held` unless the new note is clearly nearer.
fn quantise(semis: f32, scale: i32, root: i32, held: i32) -> i32 {
    if scale <= 0 {
        return semis.round() as i32;
    }
    let near = |n: i32| (semis - n as f32).abs();
    let base = semis.floor() as i32;
    let best = (base - 12..=base + 13).filter(|n| scale_has(scale, root, *n)).min_by(|a, b| near(*a).partial_cmp(&near(*b)).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(base);
    if best != held && scale_has(scale, root, held) && near(held) - near(best) < 0.12 { held } else { best }
}

impl App for ThereminApp {
    fn play_surface(&self) -> bool {
        true
    }
    /// The controls in their own order (the slide's sliders are these indices).
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        (0..NP).map(|i| crate::app::Setting { label: DEFS[i].label.into(), value: self.p.show(i) }).collect()
    }
    /// A double tap on a settings row: the control goes back to its default exactly.
    fn reset_row(&mut self, row: usize) -> bool {
        let Some(label) = self.slint_rows().get(row).map(|r| r.0.trim().to_string()) else { return false };
        self.reset_setting(&label)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if index < NP && delta != 0 {
            self.p.nudge(index, delta.signum());
        }
    }
    fn reset_setting(&mut self, label: &str) -> bool {
        match DEFS.iter().position(|d| d.label == label) {
            Some(i) => {
                self.p.set(i, DEFS[i].default);
                true
            }
            None => false,
        }
    }
    /// The Theremin takes part in MIDI ARM / DISARM (F2): disarmed, no hand source reaches it.
    fn supports_pad_lock(&self) -> bool {
        true
    }
    fn on_exit(&mut self) {
        self.release_hands();
    }
    fn on_performance_blur(&mut self) {
        self.release_hands();
    }
    fn wants_fullscreen(&self) -> bool {
        self.slide.is_some() || !self.menu
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.slide.as_ref().map(|s| s.spec.wide)
    }
    fn wide_modal(&self) -> bool {
        self.slide.is_some()
    }
    fn platter(&self) -> Option<crate::platter::Motor> {
        self.slide.as_ref().map(|s| s.motor)
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        let live = self.slide_live();
        match self.slide.take() {
            Some(s) => {
                let out = self.slide_with(|h| s.paint(&*h, live));
                self.slide = Some(s);
                out
            }
            None => Vec::new(),
        }
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        match self.slide.take() {
            Some(mut s) => {
                let r = self.slide_with(|h| s.pointer(h, x, y));
                self.slide = Some(s);
                r
            }
            None => false,
        }
    }
    fn needs_background_audio(&self) -> bool {
        self.route.external() && self.p.shown.gate.load(Ordering::Relaxed)
    }
    fn hint(&self) -> String {
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} R1 PLAY VIEW".into()
        } else {
            "HANDS PLAY \u{B7} \u{25C0}\u{25B6} VOICE \u{B7} \u{2191}\u{2193} SCALE \u{B7} R1 MENU".into()
        }
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows().into_iter().map(|r| (self.label(r), self.value(r), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let rows = self.rows();
        let mut shapes: Vec<RowShape> = rows
            .iter()
            .map(|r| match r {
                Row::P(i) => self.p.shape(*i),
                _ => RowShape::from_text(&self.value(*r), false),
            })
            .collect();
        crate::app::place_route_shapes(&mut shapes, &self.slint_rows(), &self.route.labelled_shapes());
        shapes
    }
    fn slint_selected(&self) -> usize {
        self.row
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if self.menu {
            return SlintExtra::None;
        }
        let mut fb = FrameBuffer::new();
        self.screen(&mut fb);
        kit::screen_extra(&fb)
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 || self.menu || !self.armed {
            self.grab = None;
            return;
        }
        let h = match self.grab {
            Some(h) => h,
            None => {
                // The nearer of the two hands takes the press and keeps the drag.
                let h = if (x - COL_L as f32).abs() <= (x - COL_R as f32).abs() { 0 } else { 1 };
                self.grab = Some(h);
                h
            }
        };
        self.p.vhand[h].set(closeness_at(y));
    }
    fn instance_params(&self) -> Vec<Param> {
        (0..NP).map(|i| Param { label: DEFS[i].label.into(), value: self.p.show(i), norm: Some(self.p.norm(i)) }).collect()
    }
    fn restore_params(&mut self, saved: &[Param]) {
        for s in saved {
            let Some(n) = s.norm.filter(|n| n.is_finite()) else { continue };
            if let Some(i) = DEFS.iter().position(|d| d.label == s.label) {
                self.p.set(i, DEFS[i].min + (n.clamp(0.0, 1.0) * (DEFS[i].max - DEFS[i].min) as f32).round() as i32);
            }
        }
    }
    fn tick(&mut self, input: &Input) {
        // With the slide up the knobs, shoulders and D-pad are the slide's; the hands and pads play as ever.
        let raw = input;
        let stripped;
        let input = if self.slide.is_some() {
            self.menu = false;
            stripped = crate::ui_kit::slide_kit::Slide::strip(input);
            &stripped
        } else {
            input
        };
        self.tick_own(input);
        if let Some(mut s) = self.slide.take() {
            s.tick(&mut ThHost(&self.p), raw);
            self.slide = Some(s);
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        self.screen(fb);
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.make_voice()
    }
}

impl ThereminApp {
    fn tick_own(&mut self, input: &Input) {
        let p = Arc::clone(&self.p);
        // Root is the song key's tonic while that is on; Scale 0 (free pitch) stays free.
        if let Some((root, scale)) = self.song.sync(p.get(P_ROOT), p.get(P_SCALE) - 1) {
            p.set(P_ROOT, root);
            p.set(P_SCALE, scale + 1);
        }
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        self.armed = !input.performance_off;
        if !self.armed {
            self.grab = None;
            p.vhand[0].set(0.0);
            p.vhand[1].set(0.0);
        }
        for h in 0..2 {
            let v = if self.armed { input.hands[h].max(p.vhand[h].get()) } else { 0.0 };
            p.hands[h].set(v.clamp(0.0, 1.0));
        }
        p.stick[0].set(input.stick[0]);
        p.stick[1].set(input.stick[1].max(input.mod_wheel));
        p.bend.set(input.pitch_bend);
        let pad = (0..16).filter(|i| self.armed && input.grid[*i]).min_by_key(|i| crate::pad_order::rank(*i));
        p.pad.store(pad.map_or(-1, |i| self.pad_note(i)), Ordering::Relaxed);
        if self.menu {
            let rows = self.rows();
            self.row = self.row.min(rows.len() - 1);
            if input.navigation_steps != 0 {
                self.row = (self.row as i32 + input.navigation_steps.signum()).clamp(0, rows.len() as i32 - 1) as usize;
            }
            if input.knob2 != 0 {
                self.edit(rows[self.row], input.knob2.signum());
            }
            if input.knob2_press {
                if let Row::P(i) = rows[self.row] {
                    p.set(i, DEFS[i].default);
                }
            }
        } else {
            if input.navigation_steps != 0 {
                p.nudge(P_SCALE, input.navigation_steps.signum());
            }
            if input.dial2() != 0 {
                p.nudge(P_VOICE, input.dial2().signum());
            }
            if input.dial1() != 0 {
                p.nudge(P_RANGE, input.dial1().signum());
            }
        }
    }
    fn make_voice(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        Some(Box::new(Voice {
            p: Arc::clone(&self.p),
            jacks: self.jacks.clone(),
            vib_cv: Arc::clone(&self.vib_cv),
            gain: (Arc::clone(&self.mixer_gain.0), Arc::clone(&self.mixer_gain.1)),
            bus_out: Arc::clone(&self.bus_out),
            pre: vec![0.0; BUS_FRAMES],
            modbus: Arc::clone(&self.modbus),
            src: self.src,
            notes: self.out.take().unwrap_or_else(NoteOut::detached),
            phase: [0.0; 3],
            glass: [0.0; 8],
            vib_phase: 0.0,
            vib_env: 0.0,
            pitch: 60.0,
            held: 60,
            target: 60.0,
            amp: 0.0,
            filter: 1.0,
            vowel: 0.0,
            live: false,
            note: None,
            trig_blocks: 0,
            last_voct: 0.0,
            lp: [Tpt::default(); 2],
            lpc: Coef::default(),
            formants: Formants::default(),
            body: [Tpt::default(); 3],
            bodyc: [Coef::default(); 3],
            hiss: Hiss::new(0x1234_5678),
        }))
    }
}

struct Voice {
    p: Arc<Params>,
    jacks: ModuleJacks,
    vib_cv: Arc<AtomicF32>,
    gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    bus_out: Arc<Mutex<Vec<f32>>>,
    pre: Vec<f32>,
    modbus: Arc<ModBus>,
    src: [usize; 6],
    notes: NoteOut,
    phase: [f32; 3],
    glass: [f32; 8],
    vib_phase: f32,
    vib_env: f32,
    /// The glided pitch in MIDI notes, before bend and vibrato.
    pitch: f32,
    /// The scale note the hand sits on (for the hysteresis).
    held: i32,
    target: f32,
    amp: f32,
    filter: f32,
    vowel: f32,
    live: bool,
    note: Option<u8>,
    trig_blocks: u32,
    last_voct: f32,
    lp: [Tpt; 2],
    lpc: Coef,
    formants: Formants,
    body: [Tpt; 3],
    bodyc: [Coef; 3],
    hiss: Hiss,
}

impl AudioProcessor for Voice {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        buffer.fill(0.0);
        let channels = channels.max(1);
        let frames = (buffer.len() / channels).min(self.pre.len());
        if frames == 0 || !sr.is_finite() || sr < 1000.0 {
            return;
        }
        let dt_block = frames as f32 / sr;
        let p = &self.p;
        let fired = self.jacks.poll_trig();
        let gate_cv = self.jacks.gate();
        let cv_patched = self.jacks.voct_patched();
        let cv_semis = self.jacks.semitones();
        let (voice, mode) = (p.get(P_VOICE), p.get(P_CONTROL));
        let (low, span) = (p.get(P_LOW) as f32, (p.get(P_RANGE) * 12) as f32);
        let (scale, root) = (p.get(P_SCALE), p.get(P_ROOT));
        let pitch_idx = if p.get(P_PITCH_HAND) == 0 { 1 } else { 0 };
        let (hp, hc) = (p.hands[pitch_idx].get(), p.hands[1 - pitch_idx].get());
        let (present_p, present_c) = (hp > FLOOR, hc > FLOOR);
        let pad = p.pad.load(Ordering::Relaxed);
        let norm = |h: f32| ((h - FLOOR) / (1.0 - FLOOR)).clamp(0.0, 1.0);

        // Pitch: the hand over the sensor, else a held pad, else the V/Oct jack; the jack transposes a hand.
        let mut raw = if present_p {
            low + span * norm(hp) + if cv_patched { cv_semis } else { 0.0 }
        } else if pad >= 0 {
            pad as f32
        } else if cv_patched {
            60.0 + cv_semis
        } else {
            self.target
        };
        raw = raw.clamp(0.0, 127.0);
        let q = quantise(raw, scale, root, self.held);
        self.held = q;
        let target = if scale <= 0 { raw } else { q as f32 };
        self.target = target;

        let sounding = present_p || pad >= 0 || gate_cv || fired;
        let want_volume = mode == 0 || mode == 2;
        let want_filter = mode == 1 || mode == 2;
        let open = pad >= 0 || gate_cv || fired;
        let ctl = norm(hc);
        let amp_target = (if !sounding {
            0.0
        } else if want_volume {
            if present_c { ctl.powf(1.5) } else if open { 1.0 } else { 0.0 }
        } else {
            1.0
        }) * self.jacks.level();
        let filter_target = if want_filter && present_c { ctl } else { 1.0 };
        if sounding && !self.live {
            self.pitch = target;
            self.vib_env = 0.0;
        }
        if sounding && !self.live && (present_p || pad >= 0 || gate_cv) {
            self.trig_blocks = ((TRIG_SECONDS / dt_block).ceil() as u32).max(2);
        }
        self.live = sounding;

        let vib_rate = p.get(P_VIB_RATE) as f32 / 2.0;
        let depth_ct = (p.get(P_VIB_DEPTH) as f32 * 5.0 + p.stick[1].get().max(0.0) * 60.0 + self.vib_cv.get().clamp(0.0, 1.0) * 100.0).min(150.0);
        let bend = p.stick[0].get() * 2.0 + p.bend.get() * 2.0;
        let glide = coef_for(GLIDES_MS[p.get(P_GLIDE) as usize % 10] * 0.001 + 0.002, sr);
        let (up, down) = (coef_for(0.006, sr), coef_for(0.05, sr));
        let smooth = coef_for(0.03, sr);
        let vib_in = coef_for(0.4, sr);
        let gain = (self.gain.0.get() + self.gain.1.get()).clamp(0.0, 1.0) * if self.notes.external() { 0.0 } else { 1.0 };
        let vowel_target = if voice == 1 && want_filter && present_c { ctl * 4.0 } else { p.get(P_VOWEL) as f32 };

        for n in 0..frames {
            if n % 32 == 0 {
                let f0 = 440.0 * 2f32.powf((self.pitch + bend - 69.0) / 12.0);
                let cut = if want_filter { 250.0 * 2f32.powf(self.filter * 6.3) } else { (f0 * 12.0).clamp(3000.0, 16_000.0) };
                self.lpc = Coef::new(cut.min(sr * 0.45), 0.7, sr);
                self.formants.tune(vowel_formants(self.vowel), sr);
                if voice == 2 {
                    for (k, (f, q)) in [(290.0, 5.0), (520.0, 6.0), (2800.0, 2.0)].into_iter().enumerate() {
                        self.bodyc[k] = Coef::new(f, q, sr);
                    }
                }
            }
            slew(&mut self.pitch, target, glide);
            slew(&mut self.vib_env, if sounding { 1.0 } else { 0.0 }, vib_in);
            slew(&mut self.filter, filter_target, smooth);
            slew(&mut self.vowel, vowel_target, smooth);
            let rate = if amp_target > self.amp { up } else { down };
            slew(&mut self.amp, amp_target, rate);
            self.vib_phase = (self.vib_phase + vib_rate / sr).fract();
            let semis = self.pitch + bend + depth_ct / 100.0 * (self.vib_phase * TAU).sin() * self.vib_env;
            let f0 = 440.0 * 2f32.powf((semis - 69.0) / 12.0);
            let dt = (f0 / sr).clamp(1e-5, 0.45);
            let (l, r) = match voice {
                1 => {
                    self.phase[0] = (self.phase[0] + dt).fract();
                    let buzz = kit::saw(self.phase[0], dt) + self.hiss.next() * 0.03;
                    let y = self.formants.run(buzz) * 0.5;
                    (y, y)
                }
                2 => {
                    self.phase[0] = (self.phase[0] + dt * 1.0035).fract();
                    self.phase[1] = (self.phase[1] + dt * 0.9965).fract();
                    let (a, b) = (kit::saw(self.phase[0], dt), kit::saw(self.phase[1], dt));
                    let m = (a + b) * 0.5 + self.hiss.next() * 0.015 * self.amp;
                    let mut body = 0.0;
                    for k in 0..3 {
                        body += self.body[k].run(m, &self.bodyc[k]).1 * [0.5, 0.35, 0.4][k];
                    }
                    let y = m * 0.5 + body * 0.6;
                    let w = (a - b) * 0.1;
                    (self.lp[0].run(y + w, &self.lpc).0 * 0.7, self.lp[1].run(y - w, &self.lpc).0 * 0.7)
                }
                3 => {
                    let (mut l, mut r) = (0.0, 0.0);
                    for k in 0..4 {
                        let f = f0 * GLASS_RATIO[k];
                        if f > sr * 0.45 {
                            break;
                        }
                        let d = f / sr;
                        self.glass[k] = (self.glass[k] + d).fract();
                        self.glass[4 + k] = (self.glass[4 + k] + d * 1.0021).fract();
                        l += (self.glass[k] * TAU).sin() * GLASS_AMP[k];
                        r += (self.glass[4 + k] * TAU).sin() * GLASS_AMP[k];
                    }
                    (self.lp[0].run(l, &self.lpc).0 * 0.55, self.lp[1].run(r, &self.lpc).0 * 0.55)
                }
                _ => {
                    self.phase[0] = (self.phase[0] + dt).fract();
                    let t = self.phase[0] * TAU;
                    let y = t.sin() + 0.10 * (2.0 * t + 0.3).sin() + 0.04 * (3.0 * t).sin();
                    let y = self.lp[0].run(y, &self.lpc).0 * 0.7;
                    (y, y)
                }
            };
            let (l, r) = ((l * self.amp).tanh(), (r * self.amp).tanh());
            self.pre[n] = (l + r) * 0.5;
            let frame = &mut buffer[n * channels..(n + 1) * channels];
            if channels == 1 {
                frame[0] = (l + r) * 0.5 * gain;
            } else {
                frame[0] = l * gain;
                frame[1] = r * gain;
            }
        }
        publish(&self.bus_out, &self.pre[..frames]);

        // Notes: one per pitch step while it sounds, so the pitch plays any instrument.
        let gate = sounding && self.amp > 0.01;
        let midi = (self.pitch + bend).round().clamp(0.0, 127.0) as u8;
        if gate {
            if self.note != Some(midi) {
                let vel = (40.0 + 87.0 * self.amp.min(1.0)) as u8;
                self.notes.note_on(midi, vel);
                if let Some(old) = self.note {
                    self.notes.note_off(old);
                }
                self.note = Some(midi);
            }
        } else if let Some(old) = self.note.take() {
            self.notes.note_off(old);
        }
        if gate {
            self.last_voct = ((self.pitch + bend - 60.0) / VOCT_SEMITONES_PER_UNIT).clamp(-1.0, 1.0);
        }
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        // "Pitch Hand" / "Control Hand" are named for the role, so the sensors are mapped through the Pitch hand row.
        let out = [self.last_voct, on(gate), on(self.trig_blocks > 0), self.amp.clamp(0.0, 1.0), p.hands[pitch_idx].get(), p.hands[1 - pitch_idx].get()];
        for (s, v) in self.src.iter().zip(out) {
            if *s != usize::MAX {
                self.modbus.set_source(*s, v);
            }
        }
        self.trig_blocks = self.trig_blocks.saturating_sub(1);
        p.shown.pitch.set(self.pitch + bend);
        p.shown.amp.set(self.amp);
        p.shown.filter.set(self.filter);
        p.shown.gate.store(gate, Ordering::Relaxed);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(ThereminApp::new(ctx.get(), ctx.get(), ctx.get(), ctx.try_get()))
}

#[path = "theremin/slide.rs"]
mod slide;

/// A fresh app for the slide's tests.
#[cfg(test)]
fn slide_test_app() -> ThereminApp {
    ThereminApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    struct Rig {
        app: ThereminApp,
        modbus: Arc<ModBus>,
        notes: Arc<NoteBus>,
        proc: Box<dyn AudioProcessor>,
    }

    fn rig() -> Rig {
        let modbus = Arc::new(ModBus::new());
        let notes = Arc::new(NoteBus::new());
        let mut app = ThereminApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), Some(Arc::clone(&notes)));
        app.slide = None; // these tests drive the menu and the play view; the slide has its own tests
        let proc = app.audio_processor().unwrap();
        Rig { app, modbus, notes, proc }
    }

    impl Rig {
        fn hands(&mut self, left: f32, right: f32) {
            self.app.tick(&Input { hands: [left, right], ..Default::default() });
        }
        /// `blocks` of 512 frames, left channel.
        fn play(&mut self, blocks: usize) -> Vec<f32> {
            let mut all = Vec::new();
            let mut buf = vec![0.0f32; 1024];
            for _ in 0..blocks {
                self.proc.process(&mut buf, 2, SR);
                all.extend(buf.chunks(2).map(|f| f[0]));
            }
            all
        }
        fn source(&self, name: &str) -> f32 {
            self.modbus.peek_source(self.modbus.source_index(&format!("Theremin: {name}")).unwrap())
        }
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Frequency from the zero crossings of the last part of `x`.
    fn hz(x: &[f32]) -> f32 {
        let x = &x[x.len() / 2..];
        let c = x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32;
        c / (x.len() as f32 / SR)
    }

    /// The level after the release has died away.
    fn settled(r: &mut Rig) -> f32 {
        r.play(60);
        rms(&r.play(10))
    }

    #[test]
    fn disarming_silences_the_hands_the_on_screen_hands_and_the_pads() {
        let mut r = rig();
        r.hands(0.8, 0.6);
        assert!(rms(&r.play(20)) > 0.05, "armed: both hands play");
        let off = |hands: [f32; 2]| Input { hands, performance_off: true, ..Default::default() };
        r.app.tick(&off([0.8, 0.6]));
        assert!(settled(&mut r) < 1e-3, "disarmed: the sensors no longer sound");
        assert!(!r.app.armed);
        r.app.slint_pointer_pick(COL_L as f32, 100.0);
        r.app.slint_pointer_pick(COL_R as f32, 100.0);
        r.app.tick(&off([0.0, 0.0]));
        assert!(settled(&mut r) < 1e-3, "disarmed: dragging the on-screen hands does nothing");
        let mut pads = off([0.0, 0.0]);
        pads.grid[5] = true;
        r.app.tick(&pads);
        assert!(settled(&mut r) < 1e-3, "disarmed: pads are silent too");
        r.hands(0.8, 0.6);
        assert!(r.app.armed);
        assert!(rms(&r.play(30)) > 0.05, "armed again: it plays at once");
    }

    #[test]
    fn leaving_the_app_lets_go_of_a_held_hand() {
        let mut r = rig();
        r.hands(0.8, 0.6);
        assert!(rms(&r.play(20)) > 0.05);
        r.app.on_exit();
        assert!(settled(&mut r) < 1e-3, "no stuck note after leaving");
    }

    /// Renders the armed and disarmed play views to PNGs in the folder named by PORTAMAX_THEREMIN_SHOT.
    #[test]
    #[ignore = "writes screenshots to the folder in PORTAMAX_THEREMIN_SHOT"]
    fn screenshot() {
        let Ok(dir) = std::env::var("PORTAMAX_THEREMIN_SHOT") else { return };
        let mut r = rig();
        for (name, off) in [("theremin-armed.png", false), ("theremin-disarmed.png", true)] {
            r.app.tick(&Input { hands: [0.6, 0.5], performance_off: off, ..Default::default() });
            r.play(20);
            let mut fb = FrameBuffer::new();
            r.app.draw(&mut fb);
            let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), crate::display::WIDTH as u32, crate::display::HEIGHT as u32);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let data: Vec<u8> = fb.buffer().iter().flat_map(|px| [(px >> 16) as u8, (px >> 8) as u8, *px as u8]).collect();
            enc.write_header().unwrap().write_image_data(&data).unwrap();
        }
    }

    #[test]
    fn no_hands_no_sound_and_each_hand_alone_is_silent_in_volume_mode() {
        let mut r = rig();
        r.hands(0.0, 0.0);
        assert!(rms(&r.play(8)) < 1e-4);
        r.hands(0.0, 0.6);
        assert!(rms(&r.play(20)) < 1e-3, "a pitch hand with no volume hand is silent, as on a real theremin");
        r.hands(0.7, 0.0);
        assert!(rms(&r.play(20)) < 1e-3, "and the volume hand alone has no pitch to sound");
        r.hands(0.8, 0.6);
        assert!(rms(&r.play(20)) > 0.05, "both hands play");
    }

    #[test]
    fn the_pitch_hand_sets_the_pitch_in_equal_steps_and_the_volume_hand_sets_the_level() {
        let mut r = rig();
        r.app.p.set(P_LOW, 48);
        r.app.p.set(P_RANGE, 3);
        r.app.p.set(P_VIB_DEPTH, 0);
        r.app.p.set(P_GLIDE, 0);
        // Closeness 0.02 + 0.98 / 3 -> one octave above the Low note (C3 = 130.8 Hz -> C4 = 261.6 Hz).
        r.hands(1.0, FLOOR + (1.0 - FLOOR) / 3.0);
        let a = r.play(30);
        assert!((hz(&a) - 261.6).abs() < 2.0, "{} Hz", hz(&a));
        r.hands(1.0, FLOOR + 2.0 * (1.0 - FLOOR) / 3.0);
        let b = r.play(30);
        assert!((hz(&b) - 523.3).abs() < 4.0, "{} Hz", hz(&b));
        r.hands(0.3, FLOOR + 2.0 * (1.0 - FLOOR) / 3.0);
        let soft = rms(&r.play(30));
        r.hands(1.0, FLOOR + 2.0 * (1.0 - FLOOR) / 3.0);
        let loud = rms(&r.play(30));
        assert!(loud > soft * 2.0, "loud {loud} soft {soft}");
        // The pitch also leaves as V/Oct Out (C4 = 0).
        assert!((r.source("V/Oct Out") * VOCT_SEMITONES_PER_UNIT - 12.0).abs() < 0.2, "{}", r.source("V/Oct Out"));
        assert!(r.source("Gate Out") > 0.5);
    }

    #[test]
    fn a_scale_snaps_the_pitch_and_glide_slides_between_notes() {
        let mut r = rig();
        r.app.p.set(P_VIB_DEPTH, 0);
        r.app.p.set(P_GLIDE, 0);
        r.app.p.set(P_SCALE, 2); // Major / Ionian
        r.app.p.set(P_LOW, 48);
        // 49.4 semitones above nothing: closeness for midi 61.4 (C# + 0.4), which in C major snaps to D (62)? C# is not in C major; 61.4 is nearer C (60)? no: 1.4 above C, 0.6 below D -> D.
        let hand = |midi: f32| FLOOR + (1.0 - FLOOR) * (midi - 48.0) / 36.0;
        r.hands(1.0, hand(61.4));
        r.play(30);
        assert!((r.source("V/Oct Out") * VOCT_SEMITONES_PER_UNIT - 2.0).abs() < 0.05, "{}", r.source("V/Oct Out"));
        // A slow glide: a jump to E (64) is not there after one block, and is after a second.
        r.app.p.set(P_GLIDE, 8);
        r.hands(1.0, hand(64.0));
        r.play(1);
        let early = r.source("V/Oct Out") * VOCT_SEMITONES_PER_UNIT;
        assert!(early > 2.0 && early < 3.5, "{early}");
        r.play(120);
        assert!((r.source("V/Oct Out") * VOCT_SEMITONES_PER_UNIT - 4.0).abs() < 0.1);
        // Hysteresis: hovering at the boundary between D (62) and E (64) at 63 does not chatter.
        r.app.p.set(P_GLIDE, 0);
        r.hands(1.0, hand(63.05));
        r.play(10);
        let a = r.source("V/Oct Out");
        for k in 0..10 {
            r.hands(1.0, hand(if k % 2 == 0 { 62.95 } else { 63.05 }));
            r.play(3);
            assert!((r.source("V/Oct Out") - a).abs() < 1e-3, "chatter at step {k}");
        }
    }

    /// The length of each cycle of `x` in Hz, from linearly interpolated rising zero crossings.
    fn cycle_freqs(x: &[f32]) -> Vec<f32> {
        let mut at = Vec::new();
        for i in 1..x.len() {
            if x[i - 1] < 0.0 && x[i] >= 0.0 {
                at.push(i as f32 - 1.0 + (-x[i - 1]) / (x[i] - x[i - 1]));
            }
        }
        at.windows(2).map(|w| SR / (w[1] - w[0])).collect()
    }

    #[test]
    fn vibrato_wobbles_the_pitch_and_the_stick_adds_depth() {
        let spread = |depth: i32, stick: f32| {
            let mut r = rig();
            r.app.p.set(P_VIB_DEPTH, depth);
            r.app.p.set(P_GLIDE, 0);
            r.app.tick(&Input { hands: [1.0, 0.5], stick: [0.0, stick], ..Default::default() });
            r.play(120); // the vibrato has faded in
            let f = cycle_freqs(&r.play(60));
            let (lo, hi) = f.iter().fold((f32::MAX, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
            hi / lo
        };
        assert!(spread(0, 0.0) < 1.005, "no vibrato, a steady pitch: {}", spread(0, 0.0));
        let some = spread(10, 0.0);
        assert!(some > 1.015 && some < 1.07, "10 steps of 5 cents each is 50 cents peak: {some}");
        assert!(spread(0, 1.0) > 1.02, "the stick adds depth with no preset: {}", spread(0, 1.0));
    }

    #[test]
    fn every_voice_sounds_finite_and_differently() {
        let mut spectra = Vec::new();
        for v in 0..4 {
            let mut r = rig();
            r.app.p.set(P_VOICE, v);
            r.app.p.set(P_VIB_DEPTH, 0);
            r.hands(1.0, 0.35);
            let a = r.play(60);
            assert!(a.iter().all(|x| x.is_finite() && x.abs() < 1.5), "voice {v}");
            assert!(rms(&a[a.len() / 2..]) > 0.03, "voice {v} is silent");
            // Brightness: how much of the energy is a fast change from sample to sample.
            let tail = &a[a.len() / 2..];
            let bright = tail.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / tail.iter().map(|x| x * x).sum::<f32>();
            spectra.push(bright);
        }
        let mut sorted = spectra.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        sorted.dedup_by(|a, b| (*a - *b).abs() < 0.02 * b.abs());
        assert!(sorted.len() >= 3, "the voices should not sound alike: {spectra:?}");
        assert!(spectra[0] < spectra[2], "the sine is duller than the saw string: {spectra:?}");
    }

    #[test]
    fn the_vocal_voice_morphs_its_vowel_with_the_control_hand_in_filter_mode() {
        let measure = |ctl: f32| {
            let mut r = rig();
            r.app.p.set(P_VOICE, 1);
            r.app.p.set(P_CONTROL, 1);
            r.app.p.set(P_VIB_DEPTH, 0);
            r.hands(ctl, 0.25);
            let a = r.play(80);
            let t = &a[a.len() / 2..];
            t.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / t.iter().map(|x| x * x).sum::<f32>()
        };
        // Hand far = vowel A (open, low formants); hand close = U (dark, low).  The brightness differs.
        let (a, i) = (measure(FLOOR + 0.02), measure(0.52));
        assert!((a - i).abs() > 0.02 * a.max(i), "{a} {i}");
    }

    #[test]
    fn filter_mode_needs_only_the_pitch_hand_and_the_hand_darkens_the_sound() {
        let mut r = rig();
        r.app.p.set(P_CONTROL, 1);
        r.app.p.set(P_VOICE, 2);
        r.hands(0.0, 0.4);
        assert!(rms(&r.play(30)) > 0.03, "pitch hand alone plays in Filter mode");
        let bright = |ctl: f32| {
            let mut r = rig();
            r.app.p.set(P_CONTROL, 1);
            r.app.p.set(P_VOICE, 2);
            r.hands(ctl, 0.4);
            let a = r.play(60);
            let t = &a[a.len() / 2..];
            t.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / t.iter().map(|x| x * x).sum::<f32>()
        };
        assert!(bright(1.0) > bright(0.05) * 1.2, "closer hand = brighter: {} vs {}", bright(1.0), bright(0.05));
    }

    #[test]
    fn pads_the_trig_and_v_oct_jacks_and_a_swapped_hand_all_play() {
        let mut r = rig();
        r.app.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
        let a = r.play(20);
        assert!(rms(&a) > 0.05 && r.source("Gate Out") > 0.5, "a pad plays");
        r.app.tick(&Input::default());
        r.play(40);
        assert!(r.source("Gate Out") < 0.5, "and lets go");
        // The gate jack sounds the voice at the pitch of the V/Oct jack.
        r.app.p.set(P_VIB_DEPTH, 0);
        r.app.p.set(P_GLIDE, 0);
        let v = r.modbus.index_of("Theremin: V/Oct").unwrap();
        let t = r.modbus.index_of("Theremin: Trig").unwrap();
        r.modbus.get(v).unwrap().set(12.0 / VOCT_SEMITONES_PER_UNIT);
        r.modbus.get(t).unwrap().set(1.0);
        let b = r.play(40);
        assert!(rms(&b) > 0.05);
        assert!((hz(&b) - 523.3).abs() < 5.0, "C5: {}", hz(&b));
        r.modbus.get(t).unwrap().set(0.0);
        r.play(40);
        // Left-hand players swap the hands.
        r.app.p.set(P_PITCH_HAND, 1);
        r.hands(0.5, 1.0);
        assert!(rms(&r.play(30)) > 0.03);
    }

    #[test]
    fn the_notes_it_plays_go_to_the_instrument_chosen_in_plays() {
        let mut r = rig();
        let slot = r.notes.declare_instrument("test", "Test Synth").unwrap();
        for _ in 0..300 {
            if r.app.route.label() == "Test Synth" {
                break;
            }
            r.app.route.step(1);
        }
        assert_eq!(r.app.route.label(), "Test Synth");
        r.hands(1.0, 0.5);
        let a = r.play(30);
        assert!(rms(&a) < 1e-4, "its own voice is silent while it plays another instrument");
        let notes = Arc::clone(&r.notes);
        let inbox = notes.inbox(slot).unwrap();
        assert!(inbox.any_held(), "the instrument holds the theremin's note");
        r.hands(0.0, 0.0);
        r.play(30);
        assert!(!inbox.any_held(), "and lets go when the hands leave");
    }

    #[test]
    fn a_mouse_drags_either_hand_and_leaves_it_where_it_was_dropped() {
        let mut r = rig();
        r.app.slint_pointer_pick(COL_R as f32 - 10.0, 120.0);
        r.app.slint_pointer_pick(COL_R as f32 + 40.0, 100.0);
        r.app.slint_pointer_pick(-1.0, -1.0);
        let right = r.app.p.vhand[1].get();
        assert!(right > 0.5, "{right}");
        r.app.slint_pointer_pick(COL_L as f32 + 5.0, 150.0);
        r.app.slint_pointer_pick(-1.0, -1.0);
        assert!(r.app.p.vhand[0].get() > 0.3 && r.app.p.vhand[1].get() == right, "the other hand stays");
        r.hands(0.0, 0.0);
        assert!(rms(&r.play(30)) > 0.03, "two parked hands play");
        r.app.slint_pointer_pick(COL_R as f32, 120.0);
        r.app.slint_pointer_pick(COL_R as f32, 330.0);
        r.app.slint_pointer_pick(-1.0, -1.0);
        assert_eq!(r.app.p.vhand[1].get(), 0.0, "dragged to the bottom, the hand is taken away");
    }

    #[test]
    fn menu_rows_shapes_hint_and_saved_settings_follow_the_contract() {
        let mut r = rig();
        for menu in [false, true] {
            if menu {
                r.app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
            }
            assert!(crate::contract::hint_problems(&r.app.hint()).is_empty(), "{}", r.app.hint());
            let rows = r.app.slint_rows();
            assert_eq!(rows.len(), r.app.slint_row_shapes().len());
            assert!(rows.len() > NP);
        }
        assert!(matches!(r.app.slint_extra(), SlintExtra::None), "the menu is the ordinary list");
        r.app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(matches!(r.app.slint_extra(), SlintExtra::Screen(_)), "the play view is the picture");
        r.app.p.set(P_VOICE, 3);
        r.app.p.set(P_SCALE, 5);
        r.app.p.set(P_LOW, 40);
        r.app.p.set(P_VIB_RATE, 7);
        let saved = r.app.instance_params();
        let mut b = rig();
        b.app.restore_params(&saved);
        for i in 0..NP {
            assert_eq!(b.app.p.get(i), r.app.p.get(i), "{}", DEFS[i].label);
        }
        let mut fb = FrameBuffer::new();
        r.hands(0.7, 0.5);
        r.play(10);
        r.app.draw(&mut fb);
    }

    #[test]
    fn the_audio_path_allocates_nothing() {
        let mut r = rig();
        let notes = Arc::clone(&r.notes);
        let slot = notes.declare_instrument("test", "Test Synth").unwrap();
        let _ = slot;
        for v in 0..4 {
            r.app.p.set(P_VOICE, v);
            r.hands(0.8, 0.4);
            r.play(6);
        }
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut buf = vec![0.0f32; 1024];
        let ((), n) = crate::apps::studio::tests::alloc_guard::count(|| {
            for i in 0..200 {
                r.proc.process(&mut buf, 2, SR);
                r.app.p.hands[1].set(0.2 + (i % 40) as f32 / 60.0);
            }
        });
        assert_eq!(n, 0, "the audio path made {n} allocator calls");
    }
}
