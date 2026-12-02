//! Trellis: a chord instrument. One finger plays a whole chord; the rest of the machine is about what happens
//! next to it.
//!
//! - **Chords**: eight pads on the top two rows are modifiers (triad family: Maj, Min, Sus, Dim; extension: 6,
//!   m7, M7, 9) held while a key is pressed; the bottom two rows are the keys. Extensions stack, and a held
//!   key re-voices when a modifier changes (adding only the new notes, or striking the whole chord again).
//!   A key lock turns the keys into the chords of a scale (any of sixteen), snapping out-of-scale notes to the
//!   nearest scale tone. Three play styles (Simple, Advanced, Free), inversions, a separate bass register.
//! - **Playing it**: Pad, Strum, Strum 2 oct, Slop, Arp, Arp 2 oct, Pattern, Harp. The arpeggio modes run the
//!   ARP app's own engine, locked to the shared transport (or free at this app's tempo).
//! - **Loop**: records the gestures in beats (so the loop follows the tempo): free-length or 1 to 16 bars with a
//!   count-in, layers, undo, quantise.
//! - **Sound**: an eight-voice polysynth with three engines (analog, FM, reed), a bass of its own, eight
//!   effects, 24 factory sounds and Moments for your own. See `dsp.rs`.
//! - **Notes in and out**: any MIDI keyboard (or any app that sends notes) plays the chords; the chords, the
//!   performance notes and the bass each have their own "Plays" route, so each can drive its own voices or any
//!   instrument app, and the V/Oct, Gate and Trig outputs follow them.
//!
//! Functionally inspired by chord-keyboard synthesizers such as Telepathic Instruments' Orchid (see
//! docs/ORCHID_STYLE_PARITY.md); no name, artwork, text, panel layout or factory sound of that product is used.
mod chords;
mod dsp;
mod params;
mod perf;
/// The slide (look #2 "Klaviatur"): `new()` sets it; the older tests take it away again.
pub mod slide;

use self::chords::{BassMode, Chord, Ctx, Style};
use self::dsp::{soft_limit, Blk, Snd, BASS_NAMES, FX_NAMES};
use self::params::*;
use self::perf::{Cmd, Core, LState, LoopCmd, PerfCfg, MODE_NAMES};
use crate::app::play_kit::{self as kit, KitConfig, Layer, PlayHost, PlayKit, Routes};
use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::display::FrameBuffer;
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteCvPlan, NoteOut, NoteRoute};
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12, SPLEEN_8X16};
use crate::util::AtomicF32;
use embedded_graphics::{mono_font::MonoTextStyle, pixelcolor::Rgb565, prelude::*, primitives::{PrimitiveStyle, Rectangle}, text::Text};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const NAME: &str = "Trellis";
const VIEW_NAMES: [&str; 6] = ["Scope", "Chord", "Keys", "Chord+Scope", "Tones", "Scope+Keys"];
const ENGINE_NAMES: [&str; 3] = ["Analog", "FM", "Reed"];
const EXT_BITS: [&str; 4] = ["6", "m7", "M7", "9"];

/// The menu row that is not a control: it stops the sound (`app::request_stop`, the same path as holding MIXER).
const ROW_STOP: usize = N;
/// How many rows the menu lists: every control and the STOP row.
const MENU_LEN: usize = N + 1;

/// The menu's display order, as control ids (`ROW_STOP` for the STOP row). The routes (Chords To, Play To, Bass To)
/// and STOP come first, then every other control in id order. This is only the order the menu is drawn and walked
/// in: control ids (what saved patches, the stick and hand routes, the Controls pads and the modulation inputs
/// are keyed by) never move.
const MENU_ORDER: [usize; MENU_LEN] = menu_order();

const fn menu_order() -> [usize; MENU_LEN] {
    let top = [C_ROUTE_CHORD, C_ROUTE_PERF, C_ROUTE_BASS, ROW_STOP];
    let mut out = [0usize; MENU_LEN];
    let mut n = 0;
    while n < top.len() {
        out[n] = top[n];
        n += 1;
    }
    let mut id = 0;
    while id < N {
        if id != C_ROUTE_CHORD && id != C_ROUTE_PERF && id != C_ROUTE_BASS {
            out[n] = id;
            n += 1;
        }
        id += 1;
    }
    out
}

/// Gestures on their way from the UI thread to the audio thread. The audio side only ever `try_lock`s.
struct CmdQueue(Mutex<VecDeque<Cmd>>);

impl CmdQueue {
    fn new() -> CmdQueue {
        CmdQueue(crate::util::primed_mutex(VecDeque::with_capacity(256)))
    }
    fn push(&self, c: Cmd) {
        if let Ok(mut q) = self.0.lock() {
            if q.len() < 255 {
                q.push_back(c);
            }
        }
    }
    fn pop(&self) -> Option<Cmd> {
        self.0.try_lock().ok()?.pop_front()
    }
}

struct Shared {
    vals: [AtomicF32; N],
    cv: Vec<Option<Arc<AtomicF32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    output: Arc<Mutex<Vec<f32>>>,
    peak: AtomicF32,
    voices: AtomicUsize,
    loop_state: AtomicU8,
    loop_prog: AtomicF32,
    loop_layers: AtomicU8,
    /// Notes the loop had no room for (it holds 4096 events): shown as a warning until the loop is cleared.
    loop_dropped: std::sync::atomic::AtomicU32,
    busy: AtomicBool,
    queue: CmdQueue,
}

impl Shared {
    /// A control's value with its modulation input added.
    fn eff(&self, i: usize) -> f32 {
        let mut v = self.vals[i].get();
        if let Some(Some(c)) = self.cv.get(i) {
            v += c.get();
        }
        v.clamp(0.0, 1.0)
    }

    fn step(&self, i: usize) -> usize {
        norm_step(self.eff(i), CTLS[i].steps)
    }

    fn on(&self, i: usize) -> bool {
        self.eff(i) > 0.5
    }
}

fn read_snd(p: &Shared) -> Snd {
    let e = |i| p.eff(i);
    Snd {
        engine: p.step(C_ENGINE),
        cutoff: e(C_CUTOFF),
        res: e(C_RES),
        env_amt: e(C_ENV_AMT),
        attack: e(C_ATTACK),
        decay: e(C_DECAY),
        sustain: e(C_SUSTAIN),
        release: e(C_RELEASE),
        timbre: e(C_TIMBRE),
        detune: e(C_DETUNE),
        sub: e(C_SUB),
        texture: e(C_TEXTURE),
        lfo_rate: e(C_LFO_RATE),
        vibrato: e(C_VIBRATO),
        lfo_filter: e(C_LFO_FILTER),
        level: e(C_LEVEL),
        bass_level: e(C_BASS_LEVEL),
        bass_sound: p.step(C_BASS_SOUND),
        metro_level: e(C_METRO_VOL),
        click_sound: p.step(C_CLICK_SND).min(1),
    }
}

fn read_perf(p: &Shared, clock: &Clock) -> PerfCfg {
    let follow = p.on(C_TRANSPORT);
    PerfCfg {
        mode: p.step(C_PERF_MODE),
        amt: p.eff(C_PERF_AMT),
        arp_rate: p.step(C_ARP_RATE),
        arp_gate: p.eff(C_ARP_GATE),
        swing: p.eff(C_SWING),
        dir: p.step(C_STRUM_DIR),
        bpm: if follow { clock.bpm() } else { bpm_of(p.eff(C_BPM)) },
        follow,
        quant: p.step(C_QUANT),
        sync: p.step(C_LOOP_SYNC),
        metro: p.on(C_METRO),
        bass_on: p.on(C_BASS_ON),
    }
}

struct Processor {
    p: Arc<Shared>,
    core: Core,
    clock: Arc<Clock>,
    master_prev: f32,
    raw_prev: f32,
}

impl AudioProcessor for Processor {
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        out.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 1000.0 {
            return;
        }
        let snd = read_snd(&self.p);
        let cfg = read_perf(&self.p, &self.clock);
        let amts: [f32; 8] = std::array::from_fn(|k| self.p.eff(C_FX0 + k));
        self.core.begin_block(cfg, rate);
        // Gestures land at the top of the block.
        while let Some(c) = self.p.queue.pop() {
            self.core.live(c);
        }
        let blk = Blk::new(&snd, rate);
        // The audio bus carries the voice at its own level with the Mixer fader at unity (`raw`); only `master` has the fader.
        let raw = snd.level * snd.level * 1.5;
        let master = (self.p.mix_level.get() + self.p.ext_mix_level.get()).clamp(0.0, 2.0) * raw;
        let frames = out.len() / channels;
        let (from, raw_from) = (self.master_prev, self.raw_prev);
        let step = (master - from) / frames.max(1) as f32;
        let raw_step = (raw - raw_from) / frames.max(1) as f32;
        self.master_prev = master;
        self.raw_prev = raw;
        let mut bus = self.p.output.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        let mut peak = 0.0f32;
        for (n, frame) in out.chunks_mut(channels).enumerate() {
            self.core.frame(n);
            let (l, r) = self.core.render(&snd, &blk, &amts);
            let fix = |s: f32, g: f32| {
                let s = soft_limit(s * g);
                if s.is_finite() { s } else { 0.0 }
            };
            let g = from + step * n as f32;
            let (ol, or) = (fix(l, g), fix(r, g));
            peak = peak.max(ol.abs()).max(or.abs());
            if channels == 1 {
                frame[0] = (ol + or) * 0.5;
            } else {
                frame[0] = ol;
                frame[1] = or;
            }
            if let Some(b) = bus.as_mut() {
                let rg = raw_from + raw_step * n as f32;
                b.push((fix(l, rg) + fix(r, rg)) * 0.5);
            }
        }
        drop(bus);
        self.core.end_block(frames, rate);
        let s = self.core.status;
        self.p.peak.set(peak);
        self.p.voices.store(self.core.synth.active(), Ordering::Relaxed);
        self.p.loop_state.store(s.loop_state, Ordering::Relaxed);
        self.p.loop_prog.set(s.loop_progress);
        self.p.loop_layers.store(s.loop_layers, Ordering::Relaxed);
        self.p.loop_dropped.store(s.dropped, Ordering::Relaxed);
        self.p.busy.store(self.core.busy(), Ordering::Relaxed);
    }
}

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "trellis",
        layers: vec![Layer::Native(0, "CHORDS"), Layer::Native(1, "NOTES"), Layer::Controls, Layer::Moments],
        hero: vec![[C_CUTOFF, C_RES], [C_ATTACK, C_RELEASE], [C_PERF_MODE, C_PERF_AMT], [C_FX_SEL, C_FX_AMT], [C_KEY, C_VOICING], [C_BASS_LEVEL, C_BASS_VOICING], [C_BPM, C_LOOP_SYNC], [C_LEVEL, C_TRANSPOSE]],
        browse: Some(C_SOUND),
        routes: Routes { stick_x: Some(C_CUTOFF), stick_y: Some(C_FX_AMT), hand_l: Some(C_PERF_AMT), hand_r: Some(C_RES) },
        throws: Vec::new(),
        midi_to_pads: false,
        own_expression: false,
    }
}

/// One key being held: enough to re-voice its chord when a modifier moves.
#[derive(Clone)]
struct Down {
    id: u16,
    pc: i32,
    step: Option<i32>,
    single: Option<u8>,
    vel: u8,
    types: u8,
    exts: u8,
    notes: Vec<u8>,
}

pub struct Trellis {
    p: Arc<Shared>,
    list: ParamList,
    nav: Arc<AtomicF32>,
    sensitivity: Arc<AtomicF32>,
    taken: bool,
    kit: PlayKit,
    routes: [NoteRoute; 3],
    outs: Option<[NoteOut; 3]>,
    cv_plan: Option<NoteCvPlan>,
    clock: Arc<Clock>,
    sound: usize,
    prev_pads: [bool; 16],
    prev_midi: Vec<u8>,
    last_type: Option<usize>,
    down: Vec<Down>,
    shown: Option<Chord>,
    status: String,
    /// `Trellis: V/Oct` (transposes what is played, 60 semitones per unit) and `Trellis: Trig` (plays the chord of the Key while high).
    v_oct: Arc<AtomicF32>,
    trig: Arc<AtomicF32>,
    trig_high: bool,
    semi: i32,
    /// The slide (`slide.rs`); `None`: the play view and its menu.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
}

impl Trellis {
    pub fn new(sensitivity: Arc<AtomicF32>, nav: Arc<AtomicF32>, mods: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>, notes: Option<Arc<NoteBus>>, clock: Arc<Clock>) -> Self {
        let output = bus.register(NAME);
        let (mix_level, ext_mix_level) = mixer.register(NAME, &mods);
        let cv: Vec<Option<Arc<AtomicF32>>> = CTLS.iter().map(|c| c.cv.then(|| mods.register(format!("{NAME}: {}", c.name)))).collect();
        let v_oct = mods.register(format!("{NAME}: V/Oct"));
        let trig = mods.register(format!("{NAME}: Trig"));
        let (rc, oc) = NoteRoute::new(notes.clone(), "Trellis Chords", "trellis", true);
        let (rp, op) = NoteRoute::new(notes.clone(), "Trellis Play", "trellis", true);
        let (rb, ob) = NoteRoute::new(notes, "Trellis Bass", "trellis", true);
        let mut app = Self {
            p: Arc::new(Shared {
                vals: std::array::from_fn(|i| AtomicF32::new(CTLS[i].default)),
                cv,
                mix_level,
                ext_mix_level,
                output,
                peak: AtomicF32::new(0.0),
                voices: AtomicUsize::new(0),
                loop_state: AtomicU8::new(0),
                loop_prog: AtomicF32::new(0.0),
                loop_layers: AtomicU8::new(0),
                loop_dropped: std::sync::atomic::AtomicU32::new(0),
                busy: AtomicBool::new(false),
                queue: CmdQueue::new(),
            }),
            list: ParamList::new(),
            nav,
            sensitivity,
            taken: false,
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            routes: [rc, rp, rb],
            outs: Some([oc, op, ob]),
            cv_plan: None,
            clock,
            sound: 0,
            prev_pads: [false; 16],
            prev_midi: vec![0; 128],
            last_type: None,
            down: Vec::new(),
            shown: None,
            status: String::new(),
            v_oct,
            trig,
            trig_high: false,
            semi: 0,
            slide: Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC)),
        };
        app.load_sound(0);
        app
    }

    /// Gives it `V/Oct Out`, `Gate Out` and `Trig Out` (declared by `create`).
    pub fn with_cv(mut self, plan: NoteCvPlan) -> Self {
        self.cv_plan = Some(plan);
        self
    }

    // ------------------------------------------------------------------ controls

    fn val(&self, i: usize) -> f32 {
        self.p.vals[i].get()
    }

    fn step_of(&self, i: usize) -> usize {
        norm_step(self.val(i), CTLS[i].steps)
    }

    fn set_step(&self, i: usize, s: usize) {
        self.p.vals[i].set(step_norm(s, CTLS[i].steps));
    }

    fn load_sound(&mut self, idx: usize) {
        self.sound = idx.min(NUM_SOUNDS - 1);
        let (kp, kf) = (self.p.vals[C_LOCK_PERF].get() > 0.5, self.p.vals[C_LOCK_FX].get() > 0.5);
        for i in 0..N {
            if !sound_keeps(i, kp, kf) {
                self.p.vals[i].set(CTLS[i].default);
            }
        }
        for &(i, v) in SOUNDS[self.sound].1 {
            if !sound_keeps(i, kp, kf) || ((i == C_PERF_MODE || i == C_PERF_AMT) && !kp) || ((C_FX0..C_FX0 + 8).contains(&i) && !kf) {
                self.p.vals[i].set(v);
            }
        }
    }

    fn step_sound(&mut self, d: i32) {
        if d != 0 {
            self.load_sound((self.sound as i32 + d.signum()).rem_euclid(NUM_SOUNDS as i32) as usize);
        }
    }

    fn fx_sel(&self) -> usize {
        self.step_of(C_FX_SEL).min(7)
    }

    fn loop_state(&self) -> LState {
        LState::from_index(self.p.loop_state.load(Ordering::Relaxed))
    }

    fn send(&self, c: Cmd) {
        self.p.queue.push(c);
    }

    fn loop_step(&mut self, d: i32) {
        use LState::*;
        let cmd = match (self.loop_state(), d > 0) {
            (Empty, true) => Some(LoopCmd::Record),
            (Armed | CountIn, _) => Some(LoopCmd::Stop),
            (Rec, _) => Some(LoopCmd::Stop),
            (Play, true) => Some(LoopCmd::Overdub),
            (Dub, true) => Some(LoopCmd::Play),
            (Paused, true) => Some(LoopCmd::Play),
            (Play | Dub, false) => Some(LoopCmd::Pause),
            _ => None,
        };
        if let Some(c) = cmd {
            self.send(Cmd::Loop(c));
        }
    }

    fn text(&self, i: usize) -> (String, String) {
        let v = self.p.eff(i);
        let s = norm_step(v, CTLS[i].steps);
        let pct = || format!("{:.0}%", v * 100.0);
        let onoff = || ["Off", "On"][s.min(1)].to_string();
        let mut name = CTLS[i].name.to_string();
        let value = match i {
            C_SOUND => format!("{:02} {}", self.sound + 1, SOUNDS[self.sound].0),
            C_FX_AMT => {
                name = format!("{} Amount", FX_NAMES[self.fx_sel()]);
                format!("{:.0}%", self.p.eff(C_FX0 + self.fx_sel()) * 100.0)
            }
            C_PERF_MODE => MODE_NAMES[s.min(7)].into(),
            C_PERF_AMT => perf::amt_text(self.p.step(C_PERF_MODE), v),
            C_KEY => chords::NOTE_PC[s.min(11)].into(),
            C_KEYLOCK => onoff(),
            C_SCALE => crate::app::music_scales::SCALE_TYPES[s.min(15)].0.into(),
            C_VOICING => match s as i32 - 3 {
                0 => "Root".into(),
                n => format!("Inversion {n:+}"),
            },
            C_BPM => format!("{:.0} bpm", if self.p.on(C_TRANSPORT) { self.clock.bpm() } else { bpm_of(v) }),
            C_LOOP => self.loop_state().label().to_string(),
            C_LOOP_SYNC => perf::SYNC_NAMES[s.min(5)].into(),
            C_ENGINE => ENGINE_NAMES[s.min(2)].into(),
            C_FX_SEL => FX_NAMES[s.min(7)].into(),
            C_TRANSPOSE => format!("{:+} st", s as i32 - 12),
            C_BASS_VOICING => format!("{:+} oct", s as i32 - 2),
            C_BASS_ON => onoff(),
            C_BASS_MODE => ["Root", "Key", "Octaves", "Solo"][s.min(3)].into(),
            C_BASS_SOUND => BASS_NAMES[s.min(3)].into(),
            C_STYLE => chords::STYLE_NAMES[s.min(2)].into(),
            C_EXT_ADD => ["New notes only", "Whole chord"][s.min(1)].into(),
            C_SINGLE => ["Off", "Split", "Full"][s.min(2)].into(),
            C_TYPE_LATCH => ["Auto", "Maj", "Min", "Sus", "Dim"][s.min(4)].into(),
            C_EXT_LATCH => {
                if s == 0 {
                    "None".into()
                } else {
                    EXT_BITS.iter().enumerate().filter(|(b, _)| s & (1 << b) != 0).map(|(_, n)| *n).collect::<Vec<_>>().join(" ")
                }
            }
            C_STRUM_DIR => perf::DIR_NAMES[s.min(2)].into(),
            C_ARP_RATE => perf::RATE_NAMES[s.min(7)].into(),
            C_METRO | C_VEL_SENSE | C_LOCK_PERF | C_LOCK_FX => onoff(),
            C_CLICK_SND => ["Beep", "Wood"][s.min(1)].into(),
            C_QUANT => perf::QUANT_NAMES[s.min(6)].into(),
            C_VIEW => VIEW_NAMES[s.min(5)].into(),
            C_TRANSPORT => ["Own", "Follow"][s.min(1)].into(),
            C_UNDO => "Press".into(),
            C_ROUTE_CHORD => self.routes[0].label(),
            C_ROUTE_PERF => self.routes[1].label(),
            C_ROUTE_BASS => self.routes[2].label(),
            _ => pct(),
        };
        (name, value)
    }

    fn edit(&mut self, i: usize, d: i32) {
        if d == 0 {
            return;
        }
        match i {
            C_SOUND => return self.step_sound(d),
            C_FX_AMT => return self.edit(C_FX0 + self.fx_sel(), d),
            C_LOOP => return self.loop_step(d),
            C_UNDO => return self.send(Cmd::Loop(LoopCmd::Undo)),
            C_ROUTE_CHORD | C_ROUTE_PERF | C_ROUTE_BASS => {
                self.routes[i - C_ROUTE_CHORD].step(d.signum());
                return;
            }
            C_BPM if self.p.on(C_TRANSPORT) => {
                self.clock.set_bpm((self.clock.bpm() + d as f32).clamp(crate::clock::MIN_BPM, crate::clock::MAX_BPM));
                return;
            }
            C_BPM => {
                self.p.vals[i].set((self.val(i) + d as f32 / 270.0).clamp(0.0, 1.0));
                return;
            }
            _ => {}
        }
        let steps = CTLS[i].steps;
        if steps > 0 {
            let next = (self.step_of(i) as i32 + d.signum()).clamp(0, steps as i32 - 1) as usize;
            self.set_step(i, next);
        } else {
            let step = d as f32 * 0.01 * self.sensitivity.get().max(0.01) * 10.0;
            self.p.vals[i].set((self.val(i) + step).clamp(0.0, 1.0));
        }
    }

    /// The four dials of the play screen. On the chord and note pages the kit offers the D-pad's pair (Key and
    /// Scale), so the screen shows those and the two that complete a chord player's set: the play Style and the
    /// Sound. The Controls and Moments pages keep the kit's own four.
    fn play_dials(&self, col: &crate::app::PlayColumn) -> Vec<crate::app::PlayDial> {
        if col.dials.len() != 2 {
            return col.dials.clone();
        }
        let dial = |c: usize, knob: u8| {
            let (label, mut value) = self.text(c);
            // Short forms for the narrow cell: the sound without its number, the scale's first name.
            match c {
                C_SOUND => value = SOUNDS[self.sound].0.to_string(),
                C_SCALE => value = value.split(" / ").next().unwrap_or("").to_string(),
                _ => {}
            }
            let norm = if c == C_SOUND { step_norm(self.sound, NUM_SOUNDS) } else { self.val(c) };
            crate::app::PlayDial { label, value, norm: norm.clamp(0.0, 1.0), knob }
        };
        vec![dial(C_STYLE, 0), dial(C_KEY, col.dials[0].knob), dial(C_SCALE, col.dials[1].knob), dial(C_SOUND, 0)]
    }

    /// The geek-out status on the picture's two tag lines: left the chord's notes and how many voices sound (tails
    /// count), right the key, tempo and the loop (its state and layers, FULL when it ran out of room).
    fn status_tags(&self, lock: &str) -> (String, String) {
        let voices = self.p.voices.load(Ordering::Relaxed);
        let layers = self.p.loop_layers.load(Ordering::Relaxed);
        let loop_text = match self.loop_state() {
            s if layers > 1 => format!("LOOP {} x{layers}", s.label()),
            s => format!("LOOP {}", s.label()),
        };
        let full = if self.p.loop_dropped.load(Ordering::Relaxed) > 0 { " FULL" } else { "" };
        let left = format!("{} \u{B7} {voices} VOICE{}", chords::note_list(&self.display_chord().notes).to_uppercase(), if voices == 1 { "" } else { "S" });
        (left, format!("{} \u{B7} {} \u{B7} {loop_text}{full}", lock.to_uppercase(), self.text(C_BPM).1.to_uppercase()))
    }

    fn rows(&self) -> Vec<(String, String, bool)> {
        MENU_ORDER.iter().map(|&i| {
            if i == ROW_STOP {
                return ("Stop Sound".to_string(), "Press".to_string(), false);
            }
            let (n, v) = self.text(i);
            (n, v, false)
        }).collect()
    }

    // ------------------------------------------------------------------ keys

    fn ctx(&self, types: u8, last_type: Option<usize>, exts: u8) -> Ctx {
        let p = &self.p;
        Ctx {
            types,
            last_type,
            exts,
            style: Style::from_index(p.step(C_STYLE)),
            key_lock: p.on(C_KEYLOCK),
            key: p.step(C_KEY) as i32,
            scale: p.step(C_SCALE),
            voicing: p.step(C_VOICING) as i32 - 3,
            bass_voicing: p.step(C_BASS_VOICING) as i32 - 2,
            transpose: self.transpose(),
            bass_mode: BassMode::from_index(p.step(C_BASS_MODE)),
        }
    }

    /// The triad families and extensions in force: the pads held now, plus what the Hold controls keep on.
    fn modifiers(&self, grid: &[bool; 16], ext_pads: bool) -> (u8, Option<usize>, u8) {
        let mut types = 0u8;
        for b in 0..4 {
            if grid[b] {
                types |= 1 << b;
            }
        }
        let latch = self.p.step(C_TYPE_LATCH);
        let mut last = self.last_type.filter(|&t| types & (1 << t) != 0);
        if latch > 0 {
            types |= 1 << (latch - 1);
            last = last.or(Some(latch - 1));
        }
        let mut exts = self.p.step(C_EXT_LATCH) as u8;
        if ext_pads {
            for b in 0..4 {
                if grid[4 + b] {
                    exts |= 1 << b;
                }
            }
        }
        (types, last, exts)
    }

    /// The Transpose control plus the V/Oct input, in semitones.
    fn transpose(&self) -> i32 {
        self.p.step(C_TRANSPOSE) as i32 - 12 + self.semi
    }

    fn velocity(&self, pressure: f32) -> u8 {
        if self.p.on(C_VEL_SENSE) {
            (30.0 + 97.0 * pressure.clamp(0.0, 1.0)) as u8
        } else {
            100
        }
    }

    fn bass_for(&self, pitch: u8) -> Vec<u8> {
        let o = self.p.step(C_BASS_VOICING) as i32 - 2;
        let t = self.transpose();
        let n = 36 + (pitch as i32 - 36).rem_euclid(12) + 12 * o + t;
        vec![n.clamp(0, 127) as u8]
    }

    fn voice_down(&self, d: &Down, ctx: &Ctx) -> (Chord, Cmd) {
        if let Some(p) = d.single {
            let bass = if ctx.bass_mode == BassMode::Solo { self.bass_for(p) } else { Vec::new() };
            let ch = Chord { notes: vec![p], bass: bass.clone(), root_pc: p as i32 % 12, name: chords::NOTE_PC[p as usize % 12].into(), intervals: vec![0] };
            return (ch, Cmd::on(d.id, &[p], &bass, d.vel, true));
        }
        let ch = chords::build(ctx, d.pc, d.step);
        let cmd = Cmd::on(d.id, &ch.notes, &ch.bass, d.vel, false);
        (ch, cmd)
    }

    fn press(&mut self, mut d: Down, types: u8, last: Option<usize>, exts: u8) {
        d.types = types;
        d.exts = exts;
        let ctx = self.ctx(types, last, exts);
        let (ch, cmd) = self.voice_down(&d, &ctx);
        d.notes = ch.notes.clone();
        self.shown = Some(ch);
        self.send(cmd);
        self.down.retain(|x| x.id != d.id);
        self.down.push(d);
    }

    fn lift(&mut self, id: u16) {
        if let Some(k) = self.down.iter().position(|d| d.id == id) {
            self.down.remove(k);
            self.send(Cmd::Off { id });
        }
    }

    /// Reads the pads and the MIDI keys; presses, re-voices and lifts chords.
    fn keys(&mut self, grid: [bool; 16], layer: Option<u8>, midi: &[u8; 128], midi_playing: bool) {
        // The last triad pad pressed wins among several held (outside Free).
        for b in 0..4 {
            if grid[b] && !self.prev_pads[b] {
                self.last_type = Some(b);
            }
        }
        let ext_pads = layer == Some(0);
        let (types, last, exts) = self.modifiers(&grid, ext_pads);
        let single_mode = self.p.step(C_SINGLE);
        let key_pad = |p: usize| -> Option<usize> {
            match layer {
                Some(0) => (8..16).contains(&p).then(|| if p >= 12 { p - 12 } else { p - 4 }),
                Some(1) => (4..16).contains(&p).then(|| if p >= 12 { p - 12 } else if p >= 8 { p - 8 + 4 } else { p - 4 + 8 }),
                _ => None,
            }
        };
        for p in 0..16 {
            let id = p as u16;
            let now = grid[p] && layer.is_some();
            let was = self.prev_pads[p] && self.down.iter().any(|d| d.id == id);
            let Some(k) = key_pad(p) else {
                continue;
            };
            if now && !was && !self.down.iter().any(|d| d.id == id) {
                let vel = self.velocity(0.6);
                let d = if layer == Some(0) {
                    let natural = [0, 2, 4, 5, 7, 9, 11, 12];
                    let lock = self.p.on(C_KEYLOCK);
                    Down { id, pc: if lock { 0 } else { natural[k] }, step: lock.then_some(k as i32), single: None, vel, types, exts, notes: Vec::new() }
                } else {
                    let single = single_mode == 2 || (single_mode == 1 && k >= 6);
                    let t = self.transpose();
                    Down { id, pc: k as i32, step: None, single: single.then(|| (60 + k as i32 + t).clamp(0, 127) as u8), vel, types, exts, notes: Vec::new() }
                };
                self.press(d, types, last, exts);
            } else if !now {
                self.lift(id);
            }
        }
        if layer.is_none() {
            // Pads that are not ours (the Controls layer...) let go of anything they held.
            let ids: Vec<u16> = self.down.iter().filter(|d| d.id < 16).map(|d| d.id).collect();
            for id in ids {
                self.lift(id);
            }
        }
        if midi_playing {
            for n in 0..128usize {
                let id = 0x100 + n as u16;
                let (v, was) = (midi[n], self.prev_midi[n]);
                if v > 0 && was == 0 {
                    let vel = if self.p.on(C_VEL_SENSE) { v } else { 100 };
                    let single = single_mode == 2 || (single_mode == 1 && n >= 72);
                    let t = self.transpose();
                    let d = Down { id, pc: n as i32 % 12, step: None, single: single.then(|| (n as i32 + t).clamp(0, 127) as u8), vel, types, exts, notes: Vec::new() };
                    self.press(d, types, last, exts);
                } else if v == 0 && was > 0 {
                    self.lift(id);
                }
            }
        }
        self.prev_midi.copy_from_slice(&midi[..]);
        // A modifier moved while a key is down: the chord is re-voiced.
        let mut moved = Vec::new();
        for (k, d) in self.down.iter().enumerate() {
            if d.single.is_none() && (d.types != types || d.exts != exts) {
                moved.push(k);
            }
        }
        for k in moved {
            let mut d = self.down[k].clone();
            d.types = types;
            d.exts = exts;
            let ctx = self.ctx(types, last, exts);
            let (ch, retrigger) = self.voice_down(&d, &ctx);
            let superset = d.notes.iter().all(|n| ch.notes.contains(n));
            if self.p.step(C_EXT_ADD) == 0 && superset {
                let fresh: Vec<u8> = ch.notes.iter().copied().filter(|n| !d.notes.contains(n)).collect();
                if !fresh.is_empty() {
                    self.send(Cmd::add(d.id, &fresh));
                }
            } else {
                self.send(retrigger);
            }
            d.notes = ch.notes.clone();
            self.shown = Some(ch);
            self.down[k] = d;
        }
        self.prev_pads = grid;
    }

    fn release_all(&mut self) {
        let ids: Vec<u16> = self.down.iter().map(|d| d.id).collect();
        for id in ids {
            self.lift(id);
        }
        self.prev_pads = [false; 16];
        self.prev_midi = vec![0; 128];
    }

    /// The chord the display shows: what is held, else the last one played, else the root chord of the key.
    fn display_chord(&self) -> Chord {
        self.shown.clone().unwrap_or_else(|| {
            let ctx = self.ctx(0, None, 0);
            chords::build(&ctx, ctx.key, Some(0))
        })
    }

    fn pad_layout(&self, layer: u8, pad: usize) -> String {
        match pad {
            0..=3 => chords::TYPE_NAMES[pad].into(),
            4..=7 if layer == 0 => chords::EXT_NAMES[pad - 4].into(),
            _ => {
                let (types, last, exts) = self.modifiers(&[false; 16], false);
                let ctx = self.ctx(types, last, exts);
                if layer == 0 {
                    let k = if pad >= 12 { pad - 12 } else if pad >= 8 { pad - 4 } else { return String::new() };
                    if ctx.key_lock { chords::degree_name(&ctx, k as i32) } else { chords::NOTE_PC[[0, 2, 4, 5, 7, 9, 11, 0][k]].into() }
                } else {
                    let k = if pad >= 12 { pad - 12 } else if pad >= 8 { pad - 4 } else { pad + 4 };
                    chords::NOTE_PC[k % 12].into()
                }
            }
        }
    }
}

impl Trellis {
    /// What the slide's pictures read besides the controls: the chord now (status; its notes lane 0, its bass lane
    /// 1), the output (trace), the looper's state and progress.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let raw = self.p.output.lock().map(|d| d.clone()).unwrap_or_default();
        let stride = (raw.len() / 96).max(1);
        let trace: Vec<f32> = raw.iter().step_by(stride).take(96).map(|v| v.clamp(-1.0, 1.0)).collect();
        let sounding = !self.down.is_empty() || self.shown.is_some();
        let chord = self.display_chord();
        let (notes, bass, name) = if sounding { (chord.notes.iter().map(|n| *n as f32).collect(), chord.bass.iter().map(|n| *n as f32).collect(), chord.name.clone()) } else { (Vec::new(), Vec::new(), String::new()) };
        let meters = vec![("LSTATE".into(), self.p.loop_state.load(Ordering::Relaxed) as f32), ("LPROG".into(), self.p.loop_prog.get())];
        crate::ui_kit::slide_kit::Live { meters, lanes: vec![notes, bass], trace, status: name, ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn PlayHost) -> R) -> R {
        f(self)
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> Trellis {
    Trellis::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None, Clock::shared())
}

impl PlayHost for Trellis {
    fn kit_control_count(&self) -> usize {
        N
    }
    fn kit_label(&self, i: usize) -> String {
        self.text(i.min(N - 1)).0
    }
    fn kit_value(&self, i: usize) -> String {
        self.text(i.min(N - 1)).1
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        match i {
            C_SOUND => Some(step_norm(self.sound, NUM_SOUNDS)),
            C_FX_AMT => Some(self.p.eff(C_FX0 + self.fx_sel())),
            C_LOOP | C_UNDO | C_ROUTE_CHORD | C_ROUTE_PERF | C_ROUTE_BASS => None,
            _ => Some(self.val(i)),
        }
    }
    fn kit_stepped(&self, i: usize) -> bool {
        CTLS[i.min(N - 1)].steps > 0
    }
    fn kit_steps(&self, i: usize) -> usize {
        CTLS[i.min(N - 1)].steps
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.edit(i.min(N - 1), delta);
    }
    fn kit_reset(&mut self, i: usize) {
        let i = i.min(N - 1);
        match i {
            C_SOUND => self.load_sound(self.sound),
            C_FX_AMT => self.p.vals[C_FX0 + self.fx_sel()].set(0.0),
            C_LOOP => self.send(Cmd::Loop(LoopCmd::Clear)),
            C_UNDO => self.send(Cmd::Loop(LoopCmd::Undo)),
            C_ROUTE_CHORD | C_ROUTE_PERF | C_ROUTE_BASS => self.routes[i - C_ROUTE_CHORD].reset(),
            _ => self.p.vals[i].set(CTLS[i].default),
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let i = i.min(N - 1);
        let v = v.clamp(0.0, 1.0);
        match i {
            C_SOUND => {
                let t = norm_step(v, NUM_SOUNDS);
                if t != self.sound {
                    self.load_sound(t);
                }
            }
            C_FX_AMT => self.p.vals[C_FX0 + self.fx_sel()].set(v),
            C_LOOP | C_UNDO | C_ROUTE_CHORD | C_ROUTE_PERF | C_ROUTE_BASS => {}
            _ if CTLS[i].steps > 0 => self.p.vals[i].set(step_norm(norm_step(v, CTLS[i].steps), CTLS[i].steps)),
            _ => self.p.vals[i].set(v),
        }
    }
    fn kit_snapshot(&self) -> serde_json::Value {
        serde_json::json!({ "sound": self.sound, "v": (0..N).map(|i| self.val(i)).collect::<Vec<_>>() })
    }
    fn kit_recall(&mut self, v: &serde_json::Value) {
        if let Some(s) = v["sound"].as_u64() {
            self.sound = (s as usize).min(NUM_SOUNDS - 1);
        }
        if let Some(a) = v["v"].as_array() {
            for (i, x) in a.iter().enumerate().take(N) {
                if let Some(x) = x.as_f64() {
                    if !matches!(i, C_LOOP | C_UNDO) {
                        self.p.vals[i].set((x as f32).clamp(0.0, 1.0));
                    }
                }
            }
        }
    }
    fn kit_line(&self) -> String {
        let (_, mode) = self.text(C_PERF_MODE);
        format!("{} · {}", self.display_chord().name, mode)
    }
    fn kit_pad_label(&self, layer: u8, pad: usize) -> String {
        if layer > 1 { String::new() } else { self.pad_layout(layer, pad) }
    }
    fn kit_pad_color(&self, layer: u8, pad: usize, held: bool) -> PadColor {
        if layer > 1 {
            return PadColor::Off;
        }
        if held {
            return PadColor::Green;
        }
        let (types, _, exts) = self.modifiers(&[false; 16], false);
        match pad {
            0..=3 => if types & (1 << pad) != 0 { PadColor::Red } else { PadColor::Blue },
            4..=7 if layer == 0 => if exts & (1 << (pad - 4)) != 0 { PadColor::Red } else { PadColor::Blue },
            4..=7 => PadColor::Off,
            _ => if self.down.iter().any(|d| d.id == pad as u16) { PadColor::Green } else { PadColor::Yellow },
        }
    }
    fn kit_layer_dials(&self, layer: u8) -> Option<[usize; 2]> {
        (layer <= 1).then_some([C_KEY, C_SCALE])
    }
}

// ---------------------------------------------------------------------------------------------- the screen

const BG: Rgb565 = Rgb565::new(2, 5, 4);
const PANEL: Rgb565 = Rgb565::new(5, 11, 9);
const INK: Rgb565 = Rgb565::new(28, 58, 50);
const DIM: Rgb565 = Rgb565::new(15, 33, 29);
const FAINT: Rgb565 = Rgb565::new(7, 15, 13);
const ACCENT: Rgb565 = Rgb565::new(31, 42, 6);
const LEAF: Rgb565 = Rgb565::new(8, 50, 20);

fn rect(f: &mut FrameBuffer, x: i32, y: i32, w: u32, h: u32, c: Rgb565) {
    Rectangle::new(Point::new(x, y), Size::new(w, h)).into_styled(PrimitiveStyle::with_fill(c)).draw(f).ok();
}

fn label(f: &mut FrameBuffer, s: &str, x: i32, y: i32, c: Rgb565) {
    Text::new(s, Point::new(x, y), MonoTextStyle::new(&SPLEEN_6X12, c)).draw(f).ok();
}

impl Trellis {
    fn draw_screen(&mut self, f: &mut FrameBuffer) {
        f.clear(BG).ok();
        let chord = self.display_chord();
        let held = !self.down.is_empty();
        Text::new(NAME, Point::new(16, 34), MonoTextStyle::new(&SPLEEN_16X32, LEAF)).draw(f).ok();
        label(f, "CHORD SYNTH", 18, 48, DIM);
        let (_, key) = self.text(C_KEY);
        let (_, scale) = self.text(C_SCALE);
        let lock = if self.p.on(C_KEYLOCK) { format!("{key} {scale}") } else { "KEY LOCK OFF".into() };
        label(f, &lock, 300, 22, INK);
        label(f, &format!("{}  {}", self.text(C_BPM).1, self.loop_state().label()), 300, 40, DIM);
        rect(f, 14, 58, 612, 1, FAINT);
        if self.kit.menu {
            let rows = self.rows();
            let sel = self.list.selected.min(MENU_LEN - 1);
            let first = sel.saturating_sub(10).min(MENU_LEN.saturating_sub(11));
            for (n, (name, value, _)) in rows.iter().enumerate().skip(first).take(11) {
                let y = 66 + (n - first) as i32 * 24;
                if n == sel {
                    rect(f, 14, y - 2, 612, 22, PANEL);
                    rect(f, 14, y - 2, 3, 22, ACCENT);
                }
                Text::new(name, Point::new(26, y + 12), MonoTextStyle::new(&SPLEEN_8X16, if n == sel { INK } else { DIM })).draw(f).ok();
                let v: String = value.chars().take(24).collect();
                Text::new(&v, Point::new(300, y + 12), MonoTextStyle::new(&SPLEEN_8X16, if n == sel { ACCENT } else { INK })).draw(f).ok();
            }
            return;
        }
        Text::new(&chord.name, Point::new(26, 110), MonoTextStyle::new(&SPLEEN_16X32, if held { INK } else { DIM })).draw(f).ok();
        label(f, &chords::note_list(&chord.notes), 26, 130, DIM);
        // Three octaves of keys, the chord's notes lit, the root in the accent.
        let (kx, ky, kw, kh) = (26, 150, 12, 70);
        let lit: Vec<u8> = chord.notes.iter().chain(chord.bass.iter()).copied().collect();
        let mut x = 0;
        for n in 36..=84u8 {
            if matches!(n % 12, 1 | 3 | 6 | 8 | 10) {
                continue;
            }
            let on = held && lit.contains(&n);
            rect(f, kx + x * kw, ky, (kw - 1) as u32, kh as u32, if on { ACCENT } else { Rgb565::new(27, 54, 27) });
            x += 1;
        }
        x = 0;
        for n in 36..=84u8 {
            if matches!(n % 12, 1 | 3 | 6 | 8 | 10) {
                let on = held && lit.contains(&n);
                rect(f, kx + x * kw - 4, ky, 8, (kh * 6 / 10) as u32, if on { ACCENT } else { Rgb565::new(2, 4, 3) });
            } else {
                x += 1;
            }
        }
        let col = self.kit.column(self);
        label(f, &format!("PADS {}", col.layer), 26, 244, DIM);
        let (_, mode) = self.text(C_PERF_MODE);
        let (_, amt) = self.text(C_PERF_AMT);
        label(f, &format!("PLAY {mode} {amt}   SOUND {:02} {}", self.sound + 1, SOUNDS[self.sound].0), 26, 262, INK);
        let dropped = self.p.loop_dropped.load(Ordering::Relaxed);
        if dropped > 0 {
            label(f, &format!("LOOP FULL - {dropped} NOTES NOT RECORDED"), 26, 280, ACCENT);
        } else {
            label(f, &self.status, 26, 280, DIM);
        }
        let level = self.p.peak.get().clamp(0.0, 1.0).sqrt();
        rect(f, 480, 330, 146, 8, FAINT);
        rect(f, 481, 331, (level * 144.0) as u32, 6, LEAF);
    }
}

impl App for Trellis {
    /// A double tap on a settings row puts that control back to its default exactly.
    fn reset_row(&mut self, row: usize) -> bool {
        let Some(label) = self.slint_rows().get(row).map(|r| r.0.trim().to_string()) else { return false };
        match (0..kit::PlayHost::kit_control_count(self)).find(|&i| kit::PlayHost::kit_label(self, i) == label) {
            Some(i) => {
                kit::PlayHost::kit_reset(self, i);
                true
            }
            None => false,
        }
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        kit::settings_of(self)
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        kit::params_of(self)
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        kit::restore_in(self, saved)
    }
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(self.instrument_settings())
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        kit::adjust_in(self, index, delta)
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
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.kit.led_overlay(self)
    }
    fn needs_background_audio(&self) -> bool {
        self.p.busy.load(Ordering::Relaxed)
    }
    /// The performance loop playing or overdubbing keeps going when you leave (a note still sounding does not count).
    fn self_running(&self) -> bool {
        matches!(self.loop_state(), LState::Play | LState::Dub)
    }
    fn on_enter(&mut self) {
        self.release_all();
    }
    fn on_exit(&mut self) {
        self.release_all();
    }
    crate::slide_app_hooks!();

    fn tick(&mut self, full: &Input) {
        // With the slide up the knobs, shoulders and D-pad are the slide's; the pads, MIDI, CV and hands play as ever.
        let stripped;
        let input = if self.slide.is_some() {
            self.kit.menu = false;
            stripped = crate::ui_kit::slide_kit::Slide::strip(full);
            &stripped
        } else {
            full
        };
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        self.semi = (self.v_oct.get() * 60.0).round().clamp(-36.0, 36.0) as i32;
        let high = self.trig.get() > 0.5;
        if high != self.trig_high {
            self.trig_high = high;
            if high {
                let (types, last, exts) = self.modifiers(&step.input.grid, false);
                let lock = self.p.on(C_KEYLOCK);
                let d = Down { id: 0x200, pc: self.p.step(C_KEY) as i32, step: lock.then_some(0), single: None, vel: 100, types, exts, notes: Vec::new() };
                self.press(d, types, last, exts);
            } else {
                self.lift(0x200);
            }
        }
        // The keys: the pads on the app's own layers, and any MIDI keyboard or app that sends notes.
        self.keys(step.input.grid, step.native, &input.midi_keys.0, !step.menu || true);
        if self.status.is_empty() || self.kit.menu {
            self.status.clear();
        }
        if step.menu {
            let input = &step.input;
            self.list.navigate_input(input, MENU_LEN, self.nav.get() as i32);
            // The row on screen is `selected`; the control it stands for is its id.
            let id = MENU_ORDER[self.list.selected.min(MENU_LEN - 1)];
            if id == ROW_STOP {
                if input.knob2_press || input.knob2 != 0 {
                    self.release_all();
                    crate::app::request_stop();
                }
            } else {
                self.kit_edit(id, input.knob2);
                if input.knob2_press {
                    self.kit_reset(id);
                }
            }
        }
        if let Some(mut s) = self.slide.take() {
            s.tick(self, full);
            self.slide = Some(s);
        }
    }
    fn draw(&mut self, f: &mut FrameBuffer) {
        self.draw_screen(f);
    }
    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => crate::app::SlintExtra::Screen(e),
                None => crate::app::SlintExtra::None,
            };
        }
        if self.kit.menu {
            return crate::app::SlintExtra::None;
        }
        let raw = self.p.output.lock().map(|d| d.clone()).unwrap_or_default();
        let stride = (raw.len() / 240).max(1);
        let trace: Vec<f32> = raw.iter().step_by(stride).take(240).map(|v| v.clamp(-1.0, 1.0)).collect();
        let peak = self.p.peak.get().clamp(0.0, 1.0);
        let db = if peak > 0.0001 { 20.0 * peak.log10() } else { -60.0 };
        let col = self.kit.column(self);
        let dials = self.play_dials(&col);
        let chord = self.display_chord();
        let held = !self.down.is_empty();
        let mode = self.p.step(C_PERF_MODE);
        let lit: Vec<[f32; 2]> = if held || self.shown.is_some() { chord.notes.iter().chain(chord.bass.iter()).map(|n| [*n as f32, 1.0]).collect() } else { Vec::new() };
        let root = chord.notes.first().map(|n| *n as f32).unwrap_or(-1.0);
        let view = self.p.step(C_VIEW) as f32;
        let lstate = self.p.loop_state.load(Ordering::Relaxed) as f32;
        let prog = self.p.loop_prog.get();
        let lock = if self.p.on(C_KEYLOCK) { format!("{} {}", self.text(C_KEY).1, self.text(C_SCALE).1) } else { "FREE KEYS".into() };
        let tags = self.status_tags(&lock);
        crate::app::SlintExtra::Rove(crate::app::RoveExtra {
            graph: 56,
            trace,
            curve: lit,
            curve_hi: [root, prog],
            extras: vec![vec![view, lstate, mode as f32, prog]],
            leds: (0..8).map(|m| if m == mode { 0xFFB347 } else { 0x2E4A44 }).collect(),
            led_active: mode as i32,
            kicker: "CHORD SYNTH".into(),
            title: chord.name.clone(),
            layer: col.layer,
            tag_left: tags.0,
            tag_right: tags.1,
            dials,
            footer: self.kit_line(),
            level: ((db + 48.0) / 48.0).clamp(0.0, 1.0),
            level_text: format!("{db:.1} dB"),
            picture_height: 160,
            tall: true,
            ..Default::default()
        })
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of(self, &self.slint_rows())
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        let rows: Vec<(String, String, bool)> = self.instrument_settings().into_iter().map(|x| (x.label, x.value, false)).collect();
        crate::app::play_kit::shapes_of(self, &rows)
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
        let outs = self.outs.take().unwrap_or_else(|| [NoteOut::detached(), NoteOut::detached(), NoteOut::detached()]);
        let cv = self.cv_plan.as_ref().and_then(|plan| plan.follow(outs.iter().map(|o| o.tap_handle()).collect()));
        Some(Box::new(Processor { p: Arc::clone(&self.p), core: Core::new(outs, cv, Arc::clone(&self.clock)), clock: Arc::clone(&self.clock), master_prev: 0.0, raw_prev: 0.0 }))
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<ModBus> = ctx.get();
    let plan = NoteCvPlan::declare(&modbus, "trellis", NAME);
    Box::new(Trellis::new(ctx.named("sensitivity"), ctx.named("nav_speed"), modbus, ctx.get(), ctx.get(), ctx.try_get(), Clock::shared()).with_cv(plan))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod preset_tests;
