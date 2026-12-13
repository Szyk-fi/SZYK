//! FOUNDRY: an avant-garde percussion instrument. Eleven synthesized sources (struck bars, plates, bowls and skins
//! by modal synthesis, a prepared string, dust and Geiger clicks, FM metal, breath / scrape / stick-slip friction,
//! a spring or a can, digital glitches, a sub thump) on eight lanes, each turned into rhythm by its own generator:
//! Euclidean or chance, its own length (polymeter), accents, ratchets, lay-back and humanise, two rhythms A and B
//! and a morph between them, a conductor (density, chaos, tension) that moves every lane, and lanes that are a
//! texture (a cloud of strikes) instead of hits. A resonator bank and a reverb are shared. Pads strike the lanes
//! live (velocity, pressure rolls), mute and solo them, record into the pattern, recall and store scenes, mutate.
//!
//! `sources.rs` is the sound, `gen.rs` the rhythm, `engine.rs` the audio thread, `model.rs` the state and the kits,
//! `slide.rs` the screen. docs/FOUNDRY.md says what everything does and what has not been checked. Nothing here has
//! been listened to by a person.

pub mod engine;
pub mod gen;
pub mod model;
pub mod slide;
pub mod sources;
#[cfg(test)]
mod tests;

use crate::app::play_kit::PlayHost;
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::{Clock, Transport, TransportMode};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteRoute};
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::ui_kit::slide_kit::{Live, Slide};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use gen::{Gen, M_TEXTURE};
use model::*;
use slide::*;
use sources::{MACROS, NSRC, SOURCES};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

pub const NAME: &str = "Foundry";
pub const ID: &str = "foundry";
pub const HITS_NAME: &str = "Foundry Hits";
pub const LAYERS: [&str; 3] = ["PLAY", "SOLO", "SCENES"];
/// A scene pad held this many frames stores the scene; a shorter touch recalls it.
pub const HOLD_FRAMES: u32 = 36;

const BG: Rgb565 = Rgb565::new(3, 5, 4);
const INK: Rgb565 = Rgb565::new(30, 50, 12);
const DIM: Rgb565 = Rgb565::new(14, 26, 10);

pub struct FoundryApp {
    pub m: Model,
    /// The kit as loaded: what a double tap puts a setting back to.
    pub base: Model,
    pub kit: usize,
    pub sh: Arc<Shared>,
    pub clock: Arc<Transport>,
    wiring: Option<engine::Wiring>,
    slide: Option<Slide>,
    pub sel: usize,
    pub edit_b: bool,
    pub rec: bool,
    pub scenes: [Option<Model>; NSCENES],
    pub scene: usize,
    pub layer: usize,
    prev_grid: [bool; 16],
    held_frames: [u32; 16],
    pad_done: [bool; 16],
    taps: Vec<std::time::Instant>,
    pub mutations: u64,
    pub status: String,
    status_age: u32,
    hits: NoteRoute,
    /// Action controls fire once on the way up (a slider dragged past the middle).
    act_up: [bool; N],
    flash_seen: [u32; NL],
    flash_age: [u32; NL],
}

impl FoundryApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer: Arc<MixerBus>, notes: Option<Arc<NoteBus>>) -> FoundryApp {
        let (mix_level, ext_mix_level) = mixer.register(NAME, &modbus);
        let bus = audio_bus.register(NAME);
        bus.lock().unwrap().reserve(16_384);
        let cv = [modbus.register("Foundry: Density"), modbus.register("Foundry: Chaos"), modbus.register("Foundry: Tension")];
        let inbox = notes.as_ref().and_then(|b| b.register_instrument(ID, NAME));
        let (hits, hits_out) = NoteRoute::new(notes.clone(), HITS_NAME, ID, false);
        let trig_in = std::array::from_fn(|l| Some(modbus.register(format!("{NAME}: Lane {} Trig", l + 1))));
        let voct = Some(modbus.register(format!("{NAME}: V/Oct")));
        let gate = std::array::from_fn(|l| modbus.declare_source(ID, &format!("{NAME}: Lane {} Gate", l + 1)).unwrap_or(usize::MAX));
        let vel = modbus.declare_source(ID, &format!("{NAME}: Velocity")).unwrap_or(usize::MAX);
        let outs = Some(engine::Outs { modbus: Arc::clone(&modbus), gate, vel });
        let wiring = engine::Wiring { mix_level: Some(mix_level), ext_mix_level: Some(ext_mix_level), bus: Some(bus), inbox, hits_out: Some(hits_out), cv: cv.map(Some), trig_in, voct, outs };
        FoundryApp::build(Arc::new(Transport::new(clock)), Some(wiring), hits)
    }

    /// An app with no buses (tests): its processor plays into the buffer only.
    pub fn bare() -> FoundryApp {
        let (hits, _) = NoteRoute::new(None, HITS_NAME, ID, false);
        FoundryApp::build(Arc::new(Transport::new(Arc::new(Clock::new()))), Some(engine::Wiring::default()), hits)
    }

    fn build(clock: Arc<Transport>, wiring: Option<engine::Wiring>, hits: NoteRoute) -> FoundryApp {
        let m = kit(0);
        clock.set_bpm(m.tempo);
        let sh = Arc::new(Shared::new());
        sh.publish(&m);
        FoundryApp {
            m,
            base: m,
            kit: 0,
            sh,
            clock,
            wiring,
            slide: None,
            sel: 0,
            edit_b: false,
            rec: false,
            scenes: [None; NSCENES],
            scene: 0,
            layer: 0,
            prev_grid: [false; 16],
            held_frames: [0; 16],
            pad_done: [false; 16],
            taps: Vec::new(),
            mutations: 0,
            status: String::new(),
            status_age: 0,
            hits,
            act_up: [false; N],
            flash_seen: [0; NL],
            flash_age: [99; NL],
        }
    }

    pub fn with_slide(mut self) -> FoundryApp {
        self.slide = Some(Slide::new(&SPEC));
        self
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    pub fn publish(&self) {
        self.sh.publish(&self.m);
        self.sh.sel.store(self.sel as u32, Relaxed);
    }

    pub fn load_kit(&mut self, k: usize) {
        self.kit = k % KITS.len();
        self.m = kit(self.kit);
        self.base = self.m;
        if !self.clock.follows() {
            self.clock.set_bpm(self.m.tempo);
        }
        self.publish();
        self.say(format!("KIT {}", KITS[self.kit]));
    }

    pub fn gen(&self) -> &Gen {
        let l = &self.m.lanes[self.sel];
        if self.edit_b {
            &l.b
        } else {
            &l.a
        }
    }

    fn gen_mut(&mut self) -> &mut Gen {
        let l = &mut self.m.lanes[self.sel];
        if self.edit_b {
            &mut l.b
        } else {
            &mut l.a
        }
    }

    pub fn mutate(&mut self, all: bool) {
        self.mutations += 1;
        let r = gen::hash(self.m.seed as u64 ^ self.mutations << 20);
        let lanes: Vec<usize> = if all { (0..NL).collect() } else { vec![self.sel] };
        let b = self.edit_b;
        for l in lanes {
            let g = if b { &mut self.m.lanes[l].b } else { &mut self.m.lanes[l].a };
            *g = gen::mutate(g, r ^ l as u64);
        }
        self.say(if all { "MUTATED EVERY LANE".to_string() } else { format!("MUTATED LANE {}", self.sel + 1) });
    }

    pub fn copy_ab(&mut self) {
        for l in self.m.lanes.iter_mut() {
            l.b = l.a;
        }
        self.say("A COPIED TO B");
    }

    pub fn store_scene(&mut self, i: usize) {
        self.scene = i % NSCENES;
        self.scenes[self.scene] = Some(self.m);
        self.say(format!("SCENE {} STORED", self.scene + 1));
    }

    pub fn recall_scene(&mut self, i: usize) {
        self.scene = i % NSCENES;
        match self.scenes[self.scene] {
            Some(s) => {
                self.m = s;
                if !self.clock.follows() {
                    self.clock.set_bpm(s.tempo);
                }
                self.say(format!("SCENE {}", self.scene + 1));
            }
            None => self.say(format!("SCENE {} IS EMPTY: HOLD ITS PAD OR STORE", self.scene + 1)),
        }
    }

    pub fn clear_rec(&mut self) {
        let l = &mut self.m.lanes[self.sel];
        l.rec = 0;
        l.rec_acc = 0;
        self.say(format!("LANE {} RECORDING CLEARED", self.sel + 1));
    }

    fn tap_tempo(&mut self) {
        let now = std::time::Instant::now();
        self.taps.retain(|t| now.duration_since(*t).as_secs_f32() < 2.5);
        self.taps.push(now);
        if self.taps.len() >= 2 && !self.clock.follows() {
            let n = self.taps.len();
            let span = self.taps[n - 1].duration_since(self.taps[0]).as_secs_f32() / (n - 1) as f32;
            if span > 0.1 {
                let bpm = (60.0 / span).clamp(40.0, 240.0);
                self.clock.set_bpm(bpm);
                self.m.tempo = bpm;
                self.say(format!("TAP {:.0} BPM", bpm));
            }
        }
    }

    /// A strike on lane `l` from a pad (velocity 0..1): it sounds now and, while recording and running, is written
    /// into the lane's nearest step.
    pub fn strike(&mut self, l: usize, vel: f32) {
        let l = l % NL;
        Shared::set(&self.sh.trig_vel[l], vel.clamp(0.05, 1.0));
        self.sh.trig[l].fetch_add(1, Relaxed);
        self.sel = l;
        if self.rec && self.clock.running() {
            let pos = self.sh.pos[l].load(Relaxed);
            if pos != u64::MAX {
                let ln = &mut self.m.lanes[l];
                let len = gen::lane_len(&ln.a, &ln.b, self.m.morph) as u64;
                let near = pos + (self.sh.f(&self.sh.phase) > 0.5) as u64;
                let s = (near % len) as u32;
                ln.rec |= 1 << s;
                if vel > 0.85 {
                    ln.rec_acc |= 1 << s;
                }
            }
        }
    }

    fn pads(&mut self, input: &Input) {
        for p in 0..16 {
            let down = input.grid[p];
            let was = self.prev_grid[p];
            if down {
                self.held_frames[p] = self.held_frames[p].saturating_add(1);
            }
            let lane_pad = p < 8 && self.layer < 2;
            if lane_pad {
                self.sh.held[p].store(down, Relaxed);
                Shared::set(&self.sh.press[p], if down { input.pad_pressure[p] } else { 0.0 });
            }
            if down && !was {
                self.pad_done[p] = false;
                if lane_pad {
                    let v = input.pad_strike(p);
                    self.strike(p, if v > 0.0 { v } else { 0.8 });
                } else if self.layer < 2 {
                    let l = p - 8;
                    if self.layer == 0 {
                        self.m.lanes[l].mute = !self.m.lanes[l].mute;
                    } else {
                        self.m.lanes[l].solo = !self.m.lanes[l].solo;
                    }
                } else if p >= 8 {
                    self.scene_action(p);
                }
            }
            // a scene pad: a hold stores, a short touch recalls on release
            if self.layer == 2 && p < 8 {
                if down && !self.pad_done[p] && self.held_frames[p] >= HOLD_FRAMES {
                    self.pad_done[p] = true;
                    self.store_scene(p);
                }
                if !down && was && !self.pad_done[p] {
                    self.recall_scene(p);
                }
            }
            if !down {
                self.held_frames[p] = 0;
            }
            self.prev_grid[p] = down;
        }
    }

    fn scene_action(&mut self, p: usize) {
        match p {
            8 => self.mutate(false),
            9 => self.mutate(true),
            10 => self.copy_ab(),
            11 => {
                self.edit_b = !self.edit_b;
                self.say(if self.edit_b { "EDITING B" } else { "EDITING A" });
            }
            12 => {
                self.rec = !self.rec;
                self.say(if self.rec { "RECORDING: PLAY THE PADS" } else { "RECORDING OFF" });
            }
            13 => self.clear_rec(),
            14 => self.tap_tempo(),
            _ => self.clock.toggle(),
        }
    }

    fn upkeep(&mut self) {
        self.status_age += 1;
        if self.status_age > 240 {
            self.status.clear();
        }
        for l in 0..NL {
            let f = self.sh.flash[l].load(Relaxed);
            if f != self.flash_seen[l] {
                self.flash_seen[l] = f;
                self.flash_age[l] = 0;
            } else {
                self.flash_age[l] = self.flash_age[l].saturating_add(1);
            }
        }
        if !self.clock.follows() {
            self.m.tempo = self.clock.bpm();
        }
        self.publish();
    }

    fn slide_live(&self) -> Live {
        live(self)
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn PlayHost) -> R) -> R {
        f(self)
    }

    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    pub fn flash_age(&self, l: usize) -> u32 {
        self.flash_age[l % NL]
    }

    // ---------------------------------------------------------------------------------------------- the controls

    /// Control `c`'s value in its own units.
    pub fn raw(&self, c: usize) -> f32 {
        let ln = &self.m.lanes[self.sel];
        let g = self.gen();
        let m = &self.m;
        match c {
            DENSITY => m.density,
            CHAOS => m.chaos,
            TENSION => m.tension,
            SPACE => m.space,
            TEMPO => self.clock.bpm(),
            LANE => self.sel as f32,
            MODE => ln.mode as f32,
            STEPS => g.steps as f32,
            HITS => g.hits as f32,
            ROTATE => g.rot as f32,
            CHANCE => g.chance,
            ACCENT => g.accent,
            RATCHET => g.ratchet,
            NUDGE => g.nudge,
            HUMAN => g.human,
            SOURCE => ln.src as f32,
            PITCH => ln.pitch,
            MAT => ln.mat,
            SIZE => ln.size,
            DAMP => ln.damp,
            GRIT => ln.grit,
            LEVEL => ln.level,
            PAN => ln.pan,
            SEND => ln.send,
            RESO => ln.reso,
            MUTE => ln.mute as u8 as f32,
            SOLO => ln.solo as u8 as f32,
            TEXRATE => ln.rate,
            SCATTER => ln.scatter,
            SWELL => ln.swell,
            SWING => m.swing,
            MORPH => m.morph,
            EDIT => self.edit_b as u8 as f32,
            TRANSPORT => self.clock.mode().index() as f32,
            ROOM => m.room,
            DECAY => m.decay,
            TONE => m.tone,
            RPITCH => m.reso_pitch,
            RFB => m.reso_fb,
            SCENE => self.scene as f32,
            REC => self.rec as u8 as f32,
            KIT => self.kit as f32,
            SEED => m.seed as f32,
            MASTER => m.master,
            HITSTO => self.hits.external() as u8 as f32,
            _ => 0.0,
        }
    }

    /// Sets control `c` to `v` (its own units, already in range).
    pub fn set_raw(&mut self, c: usize, v: f32) {
        let r = |v: f32| v.round();
        let sel = self.sel;
        match c {
            DENSITY => self.m.density = v,
            CHAOS => self.m.chaos = v,
            TENSION => self.m.tension = v,
            SPACE => self.m.space = v,
            TEMPO => {
                if !self.clock.follows() {
                    self.clock.set_bpm(v);
                    self.m.tempo = v;
                }
            }
            LANE => self.sel = r(v) as usize % NL,
            MODE => self.m.lanes[sel].mode = r(v) as u8,
            STEPS => {
                let g = self.gen_mut();
                g.steps = r(v) as u8;
                *g = g.sane();
            }
            HITS => {
                let g = self.gen_mut();
                g.hits = r(v) as u8;
                *g = g.sane();
            }
            ROTATE => {
                let g = self.gen_mut();
                g.rot = r(v) as u8;
                *g = g.sane();
            }
            CHANCE => self.gen_mut().chance = v,
            ACCENT => self.gen_mut().accent = v,
            RATCHET => self.gen_mut().ratchet = v,
            NUDGE => self.gen_mut().nudge = v,
            HUMAN => self.gen_mut().human = v,
            SOURCE => self.m.lanes[sel].src = (r(v) as usize).min(NSRC - 1) as u8,
            PITCH => self.m.lanes[sel].pitch = r(v),
            MAT => self.m.lanes[sel].mat = v,
            SIZE => self.m.lanes[sel].size = v,
            DAMP => self.m.lanes[sel].damp = v,
            GRIT => self.m.lanes[sel].grit = v,
            LEVEL => self.m.lanes[sel].level = v,
            PAN => self.m.lanes[sel].pan = v,
            SEND => self.m.lanes[sel].send = v,
            RESO => self.m.lanes[sel].reso = v,
            MUTE => self.m.lanes[sel].mute = v > 0.5,
            SOLO => self.m.lanes[sel].solo = v > 0.5,
            TEXRATE => self.m.lanes[sel].rate = v,
            SCATTER => self.m.lanes[sel].scatter = v,
            SWELL => self.m.lanes[sel].swell = v,
            SWING => self.m.swing = v,
            MORPH => self.m.morph = v,
            EDIT => self.edit_b = v > 0.5,
            TRANSPORT => self.clock.set_mode(if v > 0.5 { TransportMode::Follow } else { TransportMode::Own }),
            ROOM => self.m.room = v,
            DECAY => self.m.decay = v,
            TONE => self.m.tone = v,
            RPITCH => self.m.reso_pitch = r(v),
            RFB => self.m.reso_fb = v,
            SCENE => {
                let s = r(v) as usize % NSCENES;
                if s != self.scene || self.scenes[s].is_some() {
                    self.recall_scene(s);
                }
            }
            REC => self.rec = v > 0.5,
            KIT => {
                let k = r(v) as usize % KITS.len();
                if k != self.kit {
                    self.load_kit(k);
                }
            }
            SEED => self.m.seed = r(v).max(1.0) as u32,
            MASTER => self.m.master = v,
            HITSTO => {
                if v > 0.5 && !self.hits.external() {
                    self.hits.step(1);
                } else if v <= 0.5 {
                    self.hits.reset();
                }
            }
            _ => {}
        }
        self.publish();
    }

    fn act(&mut self, c: usize) {
        match c {
            STORE => self.store_scene(self.scene),
            MUTATE => self.mutate(false),
            COPY => self.copy_ab(),
            CLEAR => self.clear_rec(),
            _ => {}
        }
        self.publish();
    }

    pub fn text(&self, c: usize) -> String {
        let v = self.raw(c);
        let pct = |v: f32| format!("{:.0}%", v * 100.0);
        let ln = &self.m.lanes[self.sel];
        match c {
            TEMPO if self.clock.follows() => format!("{:.0} FOLLOW", v),
            TEMPO => format!("{:.0} BPM", v),
            LANE => format!("{} {}", self.sel + 1, SOURCES[ln.src as usize % NSRC]),
            MODE => gen::MODES[ln.mode as usize % 3].to_string(),
            STEPS | HITS => format!("{}", v as i32),
            ROTATE => format!("+{}", v as i32),
            SOURCE => SOURCES[ln.src as usize % NSRC].to_string(),
            PITCH | RPITCH => format!("{:+} ST", v as i32),
            PAN if v.abs() < 0.02 => "C".to_string(),
            PAN => format!("{}{:.0}", if v < 0.0 { "L" } else { "R" }, v.abs() * 100.0),
            MUTE | SOLO | REC => if v > 0.5 { "ON" } else { "OFF" }.to_string(),
            TEXRATE => format!("{:.1}/S", tex_rate(v)),
            SWING => format!("{:.0}%", 50.0 + 20.0 * v),
            MORPH => format!("A{:.0} B{:.0}", (1.0 - v) * 100.0, v * 100.0),
            EDIT => if self.edit_b { "B" } else { "A" }.to_string(),
            TRANSPORT => self.clock.mode().label().to_uppercase(),
            DECAY => format!("{:.1} S", decay_secs(v)),
            SCENE => format!("{}{}", self.scene + 1, if self.scenes[self.scene].is_some() { "" } else { " EMPTY" }),
            STORE => format!("TO {}", self.scene + 1),
            MUTATE => format!("{} DONE", self.mutations),
            COPY => "A TO B".to_string(),
            CLEAR => format!("{} HITS", ln.rec.count_ones()),
            KIT => KITS[self.kit].to_string(),
            SEED => format!("{}", self.m.seed),
            HITSTO => if self.hits.external() { self.hits.label() } else { "NONE".to_string() },
            NUDGE => format!("{:.0}% LATE", v * 50.0),
            _ => pct(v),
        }
    }

    pub fn label(&self, c: usize) -> String {
        let src = self.m.lanes[self.sel].src as usize % NSRC;
        match c {
            MAT => MACROS[src][0].to_string(),
            SIZE => MACROS[src][1].to_string(),
            DAMP => MACROS[src][2].to_string(),
            GRIT => MACROS[src][3].to_string(),
            _ => NAMES.get(c).copied().unwrap_or("").to_string(),
        }
    }

    /// The value a double tap puts control `c` back to (the loaded kit's, for the lane picked), if it has one.
    fn default_of(&self, c: usize) -> Option<f32> {
        let b = &self.base;
        let bl = &b.lanes[self.sel];
        let bg = if self.edit_b { &bl.b } else { &bl.a };
        Some(match c {
            DENSITY => b.density,
            CHAOS => b.chaos,
            TENSION => b.tension,
            SPACE => b.space,
            TEMPO => b.tempo,
            LANE => 0.0,
            MODE => bl.mode as f32,
            STEPS => bg.steps as f32,
            HITS => bg.hits as f32,
            ROTATE => bg.rot as f32,
            CHANCE => bg.chance,
            ACCENT => bg.accent,
            RATCHET => bg.ratchet,
            NUDGE => bg.nudge,
            HUMAN => bg.human,
            SOURCE => bl.src as f32,
            PITCH => bl.pitch,
            MAT => bl.mat,
            SIZE => bl.size,
            DAMP => bl.damp,
            GRIT => bl.grit,
            LEVEL => bl.level,
            PAN => bl.pan,
            SEND => bl.send,
            RESO => bl.reso,
            MUTE => 0.0,
            SOLO => 0.0,
            TEXRATE => bl.rate,
            SCATTER => bl.scatter,
            SWELL => bl.swell,
            SWING => b.swing,
            MORPH => b.morph,
            EDIT => 0.0,
            TRANSPORT => 0.0,
            ROOM => b.room,
            DECAY => b.decay,
            TONE => b.tone,
            RPITCH => b.reso_pitch,
            RFB => b.reso_fb,
            REC => 0.0,
            SEED => b.seed as f32,
            MASTER => b.master,
            HITSTO => 0.0,
            _ => return None,
        })
    }

    fn tick_inner(&mut self, input: &Input) {
        if input.nav_select {
            self.clock.toggle();
        }
        self.pads(input);
        self.upkeep();
    }
}

impl PlayHost for FoundryApp {
    fn kit_pads_play(&self, _layer: u8) -> bool {
        false
    }
    fn kit_control_count(&self) -> usize {
        N
    }
    fn kit_label(&self, i: usize) -> String {
        self.label(i)
    }
    fn kit_value(&self, i: usize) -> String {
        self.text(i)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        let s = SPECS.get(i)?;
        if s.action {
            return Some(0.0);
        }
        Some(((self.raw(i) - s.min) / (s.max - s.min)).clamp(0.0, 1.0))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        SPECS.get(i).is_some_and(|s| s.steps > 0)
    }
    fn kit_steps(&self, i: usize) -> usize {
        SPECS.get(i).map_or(0, |s| s.steps)
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        let Some(s) = SPECS.get(i) else { return };
        if delta == 0 {
            return;
        }
        if s.action {
            self.act(i);
            return;
        }
        if i == HITSTO {
            self.hits.step(delta.signum());
            return;
        }
        let v = (self.raw(i) + delta as f32 * s.step).clamp(s.min, s.max);
        self.set_raw(i, v);
    }
    fn kit_reset(&mut self, i: usize) {
        if let Some(v) = self.default_of(i) {
            self.set_raw(i, v);
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let Some(s) = SPECS.get(i) else { return };
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        if s.action {
            let up = v > 0.5;
            if up && !self.act_up[i] {
                self.act(i);
            }
            self.act_up[i] = up;
            return;
        }
        let mut x = s.min + v * (s.max - s.min);
        if s.steps > 0 || s.whole {
            x = x.round();
        }
        self.set_raw(i, x.clamp(s.min, s.max));
    }
}

/// One row of the flat menu (`slint_rows`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Plays,
    Inst(usize),
    Ctl(usize),
}

impl FoundryApp {
    fn menu(&self) -> Vec<Row> {
        let mut v = vec![Row::Plays];
        v.extend((0..self.hits.settings().len()).map(Row::Inst));
        v.extend((0..N).filter(|&i| i != HITSTO).map(Row::Ctl));
        v
    }
}

impl App for FoundryApp {
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn hint(&self) -> String {
        format!("{} - PADS: {} (GRID MODE CHANGES) - SELECT PLAYS", crate::ui_kit::slide_kit::HINT, LAYERS[self.layer])
    }
    crate::slide_app_hooks!();
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        (0..N).map(|i| crate::app::Setting { label: self.label(i), value: self.text(i) }).collect()
    }
    // The menu opens on "Plays" (where the Foundry Hits notes go, with that instrument's own settings listed under
    // it, as every note source does), then the controls in slide order; HITS TO is the Plays row, so it is not repeated.
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.menu()
            .into_iter()
            .map(|r| match r {
                Row::Plays => ("Plays".to_string(), self.hits.label(), false),
                Row::Inst(i) => self.hits.settings().get(i).map_or((String::new(), String::new(), false), |s| (format!("  {}", s.label), s.value.clone(), false)),
                Row::Ctl(i) => (self.label(i), self.text(i), false),
            })
            .collect()
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape as S;
        let routed = self.hits.labelled_shapes();
        self.menu()
            .into_iter()
            .map(|r| match r {
                Row::Plays => routed.first().map_or(S::Plain, |x| x.1.clone()),
                Row::Inst(i) => routed.get(i + 1).map_or(S::Plain, |x| x.1.clone()),
                Row::Ctl(i) => {
                    let s = &SPECS[i];
                    if s.action {
                        S::Readout
                    } else if s.steps > 0 {
                        S::choice((self.raw(i) - s.min).round().max(0.0) as usize, s.steps)
                    } else {
                        S::Slider(self.kit_norm(i).unwrap_or(0.0))
                    }
                }
            })
            .collect()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        match self.menu().get(index) {
            Some(Row::Plays) => self.hits.step(delta.signum()),
            Some(Row::Inst(i)) => self.hits.adjust(*i, delta),
            Some(Row::Ctl(i)) => self.kit_edit(*i, delta),
            None => {}
        }
    }
    fn reset_row(&mut self, row: usize) -> bool {
        match self.menu().get(row) {
            Some(Row::Plays) => {
                self.hits.reset();
                true
            }
            Some(Row::Ctl(i)) if self.default_of(*i).is_some() => {
                self.kit_reset(*i);
                true
            }
            _ => false,
        }
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.f(&self.sh.peak) > 0.0005
    }
    fn on_exit(&mut self) {
        for l in 0..NL {
            self.sh.held[l].store(false, Relaxed);
        }
        self.prev_grid = [false; 16];
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(LAYERS[self.layer])
    }
    fn toggle_grid_mode(&mut self) {
        self.layer = (self.layer + 1) % LAYERS.len();
        for l in 0..NL {
            self.sh.held[l].store(false, Relaxed);
        }
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        std::array::from_fn(|p| {
            if self.layer < 2 {
                if p < 8 {
                    if self.flash_age[p] < 6 {
                        PadColor::Yellow
                    } else if p == self.sel {
                        PadColor::Blue
                    } else {
                        PadColor::Green
                    }
                } else {
                    let l = &self.m.lanes[p - 8];
                    let on = if self.layer == 0 { !l.mute } else { l.solo };
                    if on {
                        PadColor::Green
                    } else {
                        PadColor::Red
                    }
                }
            } else if p < 8 {
                if p == self.scene {
                    PadColor::Yellow
                } else if self.scenes[p].is_some() {
                    PadColor::Green
                } else {
                    PadColor::Off
                }
            } else {
                match p {
                    11 if self.edit_b => PadColor::Yellow,
                    12 if self.rec => PadColor::Red,
                    15 if self.clock.running() => PadColor::Green,
                    _ => PadColor::Blue,
                }
            }
        })
    }
    fn running(&self) -> Option<bool> {
        Some(self.clock.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.clock.running() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.clock.toggle();
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        SlintExtra::None
    }
    fn tick(&mut self, input: &Input) {
        if let Some(mut s) = self.slide.take() {
            // the slide takes the knobs, shoulders, D-pad and platter; the pads play as ever
            self.tick_inner(&Slide::strip(input));
            s.tick(self, input);
            self.slide = Some(s);
            self.publish();
            return;
        }
        // no slide (tests, a host without one): K2 turns the picked lane's level, the pads play
        self.tick_inner(input);
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(engine::Engine::new(Arc::clone(&self.sh), Arc::clone(&self.clock), w)) as Box<dyn AudioProcessor>)
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INK)).draw(fb).ok();
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INK);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let mut y = 60;
        Text::new(&format!("Kit {}   {}   {}   pads {}", KITS[self.kit], self.text(TEMPO), if self.clock.running() { "running" } else { "stopped" }, LAYERS[self.layer]), Point::new(16, y), ink).draw(fb).ok();
        for l in 0..NL {
            y += 16;
            let ln = &self.m.lanes[l];
            let g = &ln.a;
            let kind = if ln.mode == M_TEXTURE { "texture".to_string() } else { format!("{} {}/{} +{}", gen::MODES[ln.mode as usize % 3], g.hits, g.steps, g.rot) };
            Text::new(&format!("{}{} {:<8} {}{}", if l == self.sel { ">" } else { " " }, l + 1, SOURCES[ln.src as usize % NSRC], kind, if ln.mute { "  muted" } else { "" }), Point::new(16, y), ink).draw(fb).ok();
        }
        Text::new(&self.status, Point::new(16, y + 24), ink).draw(fb).ok();
        Text::new("Pads 1-8 strike the lanes, 9-16 mute (GRID MODE: solo, scenes). SELECT plays.", Point::new(16, 340), dim).draw(fb).ok();
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(FoundryApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get(), ctx.try_get()).with_slide())
}

/// A fresh app with its slide up and its own buses (tests).
#[cfg(test)]
pub fn slide_test_app() -> FoundryApp {
    FoundryApp::new(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None).with_slide()
}
