//! Chipset: a chiptune instrument. Two pulse channels with four duties, a 16-step triangle, a 15-bit noise register and a
//! 32-step 4-bit wave channel, driven by a 60 Hz frame clock with step macros (volume, arpeggio, pitch, duty), the
//! fast-arpeggio chord trick, 4-bit volume steps, a speaker colour and bit/sample-rate crush. Everything is synthesised
//! here; see docs/CHIPSET.md for what the idea is and what is original.
//!
//! The sound runs on the audio thread (`engine.rs`, channels in `chan.rs`, generators in `chip.rs`, drums in
//! `drums.rs`); the five pictures are in `views.rs` and the furniture in `ui.rs`. The notes it plays go to whatever
//! instrument "Plays" names (the note-bus convention); with it left on Chipset itself, Chipset is heard.

#![allow(dead_code)]

pub mod chan;
pub mod chip;
pub mod drums;
pub mod engine;
pub mod fft;
pub mod macros;
pub mod model;
pub mod shared;
pub mod snap;
pub mod ui;
pub mod views;
pub mod voices;

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
pub(crate) mod tests;

use crate::app::music_scales::ROOT_NAMES;
use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::util::AtomicF32;
use engine::*;
use macros::*;
use model::*;
use shared::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;
use views::*;

pub const NAME: &str = "Chipset";
pub const ID: &str = "chipset";
pub const STATUS_FRAMES: u32 = 150;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    P(usize),
    Plays,
    /// A setting of the instrument the notes go to, listed under Plays in the list view.
    Inst(usize),
}

/// The settings sheet in pages of twelve: PLAY, CHIP, SOUND and LOOK.
pub const PAGES: [(usize, usize); 4] = [(0, 12), (12, 12), (24, 12), (36, 3)];
pub const PAGE_TITLES: [&str; 4] = ["PLAY", "CHIP", "SOUND", "LOOK"];
pub const ROWS: [Row; 39] = [
    Row::Plays,
    Row::P(P_VOICE),
    Row::P(P_VOICING),
    Row::P(P_KEYS),
    Row::P(P_SCALE),
    Row::P(P_ROOT),
    Row::P(P_LOW),
    Row::P(P_CHORD),
    Row::P(P_ARPSPD),
    Row::P(P_ARPORD),
    Row::P(P_GLIDE),
    Row::P(P_SPLIT),
    Row::P(P_CLOCK),
    Row::P(P_TUNING),
    Row::P(P_DUTYSW),
    Row::P(P_DECAY),
    Row::P(P_LENGTH),
    Row::P(P_VIB),
    Row::P(P_VIBRATE),
    Row::P(P_VIBDLY),
    Row::P(P_TREM),
    Row::P(P_SLIDE),
    Row::P(P_NOISEMODE),
    Row::P(P_NOISEPITCH),
    Row::P(P_ALIAS),
    Row::P(P_MIX),
    Row::P(P_BITS),
    Row::P(P_RATE),
    Row::P(P_COLOUR),
    Row::P(P_PAN),
    Row::P(P_VEL),
    Row::P(P_PRESS),
    Row::P(P_BEND),
    Row::P(P_ECHO),
    Row::P(P_SPACE),
    Row::P(P_WAVE),
    Row::P(P_THEME),
    Row::P(P_CRT),
    Row::P(P_VIEW),
];

pub fn page_of(row: usize) -> usize {
    PAGES.iter().position(|(a, n)| row >= *a && row < a + n).unwrap_or(0)
}

/// Settings that are choices (drawn as segments) rather than numbers.
fn is_choice(i: usize) -> bool {
    matches!(i, P_VOICE | P_VOICING | P_KEYS | P_SCALE | P_ROOT | P_CHORD | P_ARPORD | P_CLOCK | P_TUNING | P_DUTYSW | P_NOISEMODE | P_ALIAS | P_MIX | P_COLOUR | P_PAN | P_VEL | P_PRESS | P_WAVE | P_THEME | P_CRT | P_VIEW)
}

pub struct Wiring {
    pub sh: Arc<Shared>,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
    pub notes: NoteOut,
    pub modbus: Arc<ModBus>,
    pub src: [usize; 2],
    pub cv: [Arc<AtomicF32>; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Grab {
    None,
    Key(u8),
    Wave(i32),
    Mac(i32),
}

pub struct ChipsetApp {
    pub sh: Arc<Shared>,
    wiring: Option<Wiring>,
    route: NoteRoute,
    pub vis: Visuals,
    pub live: Live,
    pub focus: usize,
    pub menu: bool,
    pub status: String,
    status_age: u32,
    pub mac_instr: usize,
    pub mac_line: usize,
    pub mac_mode: usize,
    grab: Grab,
    down: bool,
    touch_note: Option<(u8, u8)>,
    pad_note: [Option<u8>; 16],
    midi_prev: [u8; 128],
    armed: bool,
    preset_request: bool,
    last_select: u32,
    pub frames: u32,
    pub layout: crate::snap_input::Layout,
    pub snap: snap::SnapState,
}

impl ChipsetApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, notes: Option<Arc<NoteBus>>) -> ChipsetApp {
        let (mix_level, ext_mix_level) = mixer.register(NAME, &modbus);
        let bus_mix = bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let cv = [modbus.register("Chipset: Space"), modbus.register("Chipset: Crush")];
        let names = ["V/Oct Out", "Gate Out"];
        let src = std::array::from_fn(|i| modbus.declare_source(ID, &format!("{NAME}: {}", names[i])).unwrap_or(usize::MAX));
        let (route, out) = NoteRoute::new(notes, NAME, ID, true);
        let sh = Arc::new(Shared::new());
        sh.load_voice();
        let wiring = Wiring { sh: Arc::clone(&sh), mix_level, ext_mix_level, bus_mix, notes: out, modbus, src, cv };
        ChipsetApp::build(sh, Some(wiring), route)
    }

    /// An app with no audio wiring (the tests build their own engine on its link).
    pub fn bare() -> ChipsetApp {
        let (route, _out) = NoteRoute::new(None, NAME, ID, true);
        let sh = Arc::new(Shared::new());
        sh.load_voice();
        ChipsetApp::build(sh, None, route)
    }

    fn build(sh: Arc<Shared>, wiring: Option<Wiring>, route: NoteRoute) -> ChipsetApp {
        ChipsetApp {
            sh,
            wiring,
            route,
            vis: Visuals::new(),
            live: Live::new(),
            focus: 0,
            menu: false,
            status: String::new(),
            status_age: 0,
            mac_instr: 0,
            mac_line: 0,
            mac_mode: 0,
            grab: Grab::None,
            down: false,
            touch_note: None,
            pad_note: [None; 16],
            midi_prev: [0; 128],
            armed: true,
            preset_request: false,
            last_select: 1000,
            frames: 0,
            layout: snap::ROVE,
            snap: snap::SnapState::default(),
        }
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    pub fn theme(&self) -> Theme {
        theme(self.sh.get(P_THEME))
    }

    // ------------------------------------------------------------------ the rows

    pub fn label(&self, r: Row) -> String {
        match r {
            Row::P(i) => DEFS[i].label.to_string(),
            Row::Plays => "Plays".to_string(),
            Row::Inst(i) => format!("  {}", self.route.settings().get(i).map_or(String::new(), |s| s.label.clone())),
        }
    }

    pub fn show(&self, i: usize) -> String {
        let v = self.sh.get(i);
        let pick = |names: &[&str]| names[(v.max(0) as usize).min(names.len() - 1)].to_string();
        match i {
            P_VOICE => voices::voice(v).name.to_uppercase(),
            P_VOICING => pick(&VOICINGS),
            P_KEYS => pick(&KEYS),
            P_SCALE => scale_label(v),
            P_ROOT => ROOT_NAMES[v.rem_euclid(12) as usize].to_string(),
            P_LOW => note_name(v),
            P_CHORD => CHORDS[(v.max(0) as usize).min(CHORDS.len() - 1)].0.to_string(),
            P_ARPSPD => format!("{v} FR"),
            P_ARPORD => pick(&ARP_ORDERS),
            P_GLIDE => format!("{:.0} MS", GLIDES_MS[v.clamp(0, 9) as usize]),
            P_SPLIT => match split_note(v) {
                None => "OFF".to_string(),
                Some(n) => note_name(n as i32),
            },
            P_CLOCK => CLOCKS[v.clamp(0, 3) as usize].0.to_string(),
            P_TUNING => pick(&TUNINGS),
            P_DUTYSW => pick(&DUTYSWEEPS),
            P_DECAY => {
                if v == 0 {
                    "OFF".to_string()
                } else {
                    v.to_string()
                }
            }
            P_LENGTH => {
                if v == 0 {
                    "OFF".to_string()
                } else {
                    format!("{} HF", chip::LENGTHS[v.clamp(0, 15) as usize])
                }
            }
            P_VIB | P_TREM | P_ECHO | P_SPACE => format!("{}%", v * 10),
            P_VIBRATE => format!("{:.1} HZ", 2.0 + v as f32 * 0.8),
            P_VIBDLY => format!("{} FR", v * 3),
            P_SLIDE => format!("{:+} ST", v),
            P_NOISEMODE => pick(&NOISEMODES),
            P_NOISEPITCH => {
                if v == 0 {
                    "NOTE".to_string()
                } else {
                    format!("TIMER {}", v - 1)
                }
            }
            P_ALIAS => pick(&ALIASES),
            P_MIX => pick(&MIXERS),
            P_BITS => format!("{} BIT", BITS[v.clamp(0, 8) as usize]),
            P_RATE => format!("{:.1} KHZ", RATES[v.clamp(0, 7) as usize] / 1000.0),
            P_COLOUR => pick(&COLOURS),
            P_PAN => pick(&PANS),
            P_VEL => pick(&VELS),
            P_PRESS => pick(&PRESSES),
            P_BEND => format!("{v} ST"),
            P_WAVE => pick(&WAVE_NAMES),
            P_THEME => pick(&THEMES),
            P_CRT => pick(&CRTS),
            P_VIEW => pick(&VIEWS),
            _ => v.to_string(),
        }
    }

    pub fn value(&self, r: Row) -> String {
        match r {
            Row::P(i) => self.show(i),
            Row::Plays => self.route.label(),
            Row::Inst(i) => self.route.settings().get(i).map_or(String::new(), |s| s.value.clone()),
        }
    }

    pub fn frac(&self, r: Row) -> f32 {
        match r {
            Row::P(i) => self.sh.t.norm(i),
            _ => 0.0,
        }
    }

    pub fn adjust(&mut self, r: Row, d: i32, coarse: bool) {
        if d == 0 {
            return;
        }
        let n = d.abs().min(8);
        match r {
            Row::P(i) => {
                for _ in 0..n {
                    if coarse && i == P_LOW {
                        self.sh.t.set(i, self.sh.get(i) + 12 * d.signum());
                    } else {
                        self.sh.t.nudge(i, d);
                    }
                }
                if i == P_VOICE || i == P_WAVE {
                    self.sh.load_voice();
                }
                if i == P_KEYS {
                    self.sh.lift_all();
                }
            }
            Row::Plays => self.route.step(d.signum()),
            Row::Inst(i) => self.route.adjust(i, d.signum()),
        }
    }

    pub fn reset(&mut self, r: Row) {
        match r {
            Row::P(i) => {
                self.sh.t.reset(i);
                if i == P_VOICE || i == P_WAVE {
                    self.sh.load_voice();
                }
            }
            Row::Plays => self.route.reset(),
            Row::Inst(_) => {}
        }
    }

    /// The rows as the list view sees them: Plays first with the instrument's own settings under it, then the rest.
    pub fn list(&self) -> Vec<Row> {
        let mut v = vec![Row::Plays];
        v.extend((0..self.route.settings().len()).map(Row::Inst));
        v.extend(ROWS.iter().copied().filter(|r| *r != Row::Plays));
        v
    }

    pub fn row(&self) -> Row {
        ROWS[self.focus.min(ROWS.len() - 1)]
    }

    pub fn page(&self) -> usize {
        page_of(self.focus)
    }

    fn page_texts(&self) -> Vec<RowText> {
        let (a, n) = PAGES[self.page()];
        ROWS[a..a + n].iter().map(|&r| RowText { label: self.label(r), value: self.value(r), frac: self.frac(r) }).collect()
    }

    pub fn view(&self) -> usize {
        self.sh.get(P_VIEW).clamp(0, NVIEWS as i32 - 1) as usize
    }

    pub fn set_view(&mut self, v: usize) {
        self.sh.t.set(P_VIEW, v as i32);
    }

    /// The note a pad plays: the scale from the Low note, lowest pad first (or the drum kit in DRUMS mode).
    pub fn pad_note_of(&self, pad: usize) -> i32 {
        let rank = crate::pad_order::rank(pad);
        if self.sh.get(P_KEYS) == 2 {
            return 36 + rank as i32;
        }
        let (low, scale, root) = (self.sh.get(P_LOW), self.sh.get(P_SCALE), self.sh.get(P_ROOT));
        if scale <= 0 {
            return (low + rank as i32).clamp(0, 127);
        }
        let mask = ScaleMask::new(scale, root);
        let first = mask.nearest(low);
        mask.step(first, rank as i32).clamp(0, 127)
    }

    // ------------------------------------------------------------------ touch

    fn wave_at(&mut self, x: f32, y: f32) {
        let i = (((x - WG_X as f32) / WG_CW as f32).floor() as i32).clamp(0, 31);
        let level = 15 - (((y - WG_Y as f32) / WG_CH as f32).floor() as i32).clamp(0, 15);
        let last = if let Grab::Wave(l) = self.grab { l } else { i };
        let (a, b) = (last.min(i), last.max(i));
        for s in a..=b {
            // a straight line between the two touches
            let t = if b == a { 1.0 } else { (s - last) as f32 / (i - last) as f32 };
            let v = if i == last { level } else { (self.sh.edit.wave[last.clamp(0, 31) as usize].load(Relaxed) as f32 + (level as f32 - self.sh.edit.wave[last.clamp(0, 31) as usize].load(Relaxed) as f32) * t.clamp(0.0, 1.0)).round() as i32 };
            self.sh.edit.wave[s as usize].store(v.clamp(0, 15) as u8, Relaxed);
        }
        self.sh.edit.rev.fetch_add(1, Relaxed);
        self.vis.cursor = i as u8;
        self.grab = Grab::Wave(i);
        let k = &self.sh.edit.kinds;
        if !(0..3).any(|n| k[n].load(Relaxed) == 2) {
            self.say("THIS VOICE HAS NO WAVE CHANNEL: PICK ONE WITH A WAVE");
        }
    }

    fn mac_at(&mut self, x: f32, y: f32, first: bool) {
        let i = (((x - MG_X as f32) / MG_CW as f32).floor() as i32).clamp(0, 31);
        let (lo, hi) = macro_geometry(self.mac_line);
        let mut m = self.sh.edit.macro_of(self.mac_instr, self.mac_line);
        match self.mac_mode {
            0 => {
                let t = ((y - (MG_Y + MG_RAIL + 4) as f32) / (MG_VH - 8) as f32).clamp(0.0, 1.0);
                let v = (hi as f32 - t * (hi - lo) as f32).round() as i32;
                self.sh.edit.set_step(self.mac_instr, self.mac_line, i as usize, v.clamp(lo, hi) as i8);
                self.grab = Grab::Mac(i);
            }
            _ if !first => {}
            1 | 2 => {
                if (i as usize) < m.len as usize {
                    let slot = if self.mac_mode == 1 { &mut m.loop_at } else { &mut m.rel_at };
                    *slot = if *slot == i as u8 { NONE } else { i as u8 };
                    self.sh.edit.put_macro(self.mac_instr, self.mac_line, &m);
                }
            }
            _ => {
                m.len = (i as u8 + 1).min(MLEN as u8);
                for s in 0..m.len as usize {
                    if s >= self.sh.edit.macro_of(self.mac_instr, self.mac_line).len as usize {
                        m.v[s] = if s > 0 { m.v[s - 1] } else { default_of(self.mac_line) };
                    }
                }
                self.sh.edit.put_macro(self.mac_instr, self.mac_line, &m);
            }
        }
    }

    fn key_at(&self, x: f32, y: f32) -> Option<(u8, u8)> {
        let drums = self.live.drums;
        let notes = self.live.key_notes();
        for (i, n) in notes.iter().enumerate() {
            let (kx, ky, kw, kh) = key_rect(i, drums);
            if x >= kx as f32 && x < (kx + kw) as f32 && y >= ky as f32 && y < (ky + kh) as f32 {
                let vel = (60.0 + 67.0 * ((y - ky as f32) / kh as f32).clamp(0.0, 1.0)) as u8;
                return Some((*n as u8, vel));
            }
        }
        None
    }

    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.down = false;
            self.grab = Grab::None;
            self.touch_note = None;
            return;
        }
        let first = !self.down;
        self.down = true;
        if !first {
            match self.grab {
                Grab::Wave(_) => self.wave_at(x, y),
                Grab::Mac(_) => self.mac_at(x, y, false),
                Grab::Key(_) => {
                    let k = self.key_at(x, y);
                    self.touch_note = if self.armed { k } else { None };
                    self.grab = k.map_or(Grab::None, |k| Grab::Key(k.0));
                }
                _ => {}
            }
            return;
        }
        let rows_on_page = PAGES[self.page()].1;
        for hit in hits(self.view(), self.menu, rows_on_page) {
            if !hit.contains(x, y) {
                continue;
            }
            match hit.id {
                HitId::Tab(i) => self.set_view(i),
                HitId::Menu => self.menu = true,
                HitId::VoicePrev => {
                    self.adjust(Row::P(P_VOICE), -1, false);
                    self.say(self.show(P_VOICE));
                }
                HitId::VoiceNext => {
                    self.adjust(Row::P(P_VOICE), 1, false);
                    self.say(self.show(P_VOICE));
                }
                HitId::Keys => {
                    let k = segment_at(KEYS_SEG, 3, x) as i32;
                    if k != self.sh.get(P_KEYS) {
                        self.sh.t.set(P_KEYS, k);
                        self.sh.lift_all();
                    }
                }
                HitId::Presets | HitId::SheetPresets => self.preset_request = true,
                HitId::Plot => {
                    if self.view() == 1 && self.armed {
                        if let Some(k) = self.key_at(x, y) {
                            self.touch_note = Some(k);
                            self.grab = Grab::Key(k.0);
                        }
                    }
                }
                HitId::Row(i) => {
                    let (a, _) = PAGES[self.page()];
                    let g = a + i;
                    if self.focus == g {
                        let (rx, _, rw, _) = row_rect(i);
                        let mid = (rx + rw / 2) as f32;
                        self.adjust(ROWS[g], if x >= mid { 1 } else { -1 }, false);
                    } else {
                        self.focus = g;
                    }
                }
                HitId::Page => {
                    let next = (self.page() + 1) % PAGES.len();
                    self.focus = PAGES[next].0;
                }
                HitId::Release => {
                    self.let_go();
                    self.say("ALL NOTES RELEASED");
                }
                HitId::Close => self.menu = false,
                HitId::WaveGrid => self.wave_at(x, y),
                HitId::WavePrev | HitId::WaveNext => {
                    self.adjust(Row::P(P_WAVE), if hit.id == HitId::WavePrev { -1 } else { 1 }, false);
                    self.say(format!("WAVE: {}", self.show(P_WAVE)));
                }
                HitId::WaveInvert => {
                    let w = self.sh.edit.wave_table();
                    let inv: [u8; 32] = std::array::from_fn(|i| 15 - w[i].min(15));
                    self.sh.edit.set_wave(&inv);
                }
                HitId::WaveSmooth => {
                    let w = self.sh.edit.wave_table();
                    let sm: [u8; 32] = std::array::from_fn(|i| {
                        let (a, b, c) = (w[(i + 31) % 32] as u32, w[i] as u32, w[(i + 1) % 32] as u32);
                        ((a + 2 * b + c + 2) / 4) as u8
                    });
                    self.sh.edit.set_wave(&sm);
                }
                HitId::MacLine(i) => self.mac_line = i.min(3),
                HitId::MacInstr => self.mac_instr = segment_at(MAC_INSTR, 2, x),
                HitId::MacMode => self.mac_mode = segment_at(MAC_MODE, 4, x),
                HitId::MacGrid => self.mac_at(x, y, true),
            }
            return;
        }
    }

    // ------------------------------------------------------------------ the frame

    fn handle(&mut self, input: &Input) {
        let sh = Arc::clone(&self.sh);
        self.armed = !input.performance_off;
        sh.armed.store(self.armed, Relaxed);
        if !self.armed {
            self.grab = Grab::None;
            self.touch_note = None;
        }
        // what is held, from the touch, the pads and a MIDI keyboard (one velocity for each note)
        let mut want = [0u8; 128];
        let mut press: f32 = 0.0;
        if self.armed {
            if let Some((n, v)) = self.touch_note {
                want[n as usize] = want[n as usize].max(v);
            }
            for pad in 0..16 {
                if input.grid[pad] {
                    let n = self.pad_note_of(pad).clamp(0, 127) as u8;
                    let p = input.pad_pressure[pad];
                    let v = (35.0 + 92.0 * input.pad_strike(pad).clamp(0.0, 1.0)).round() as u8;
                    want[n as usize] = want[n as usize].max(v.max(1));
                    press = press.max(p);
                    self.pad_note[pad] = Some(n);
                } else {
                    self.pad_note[pad] = None;
                }
            }
            for n in 0..128 {
                let v = input.midi_keys.0[n];
                if v > 0 {
                    want[n] = want[n].max(v);
                }
            }
            press = press.max(input.aftertouch);
        }
        for n in 0..128 {
            sh.keys[n].store(want[n], Relaxed);
        }
        sh.pressure.set(press.clamp(0.0, 1.0));
        sh.bend.set(((if input.stick[0].abs() < 0.04 { 0.0 } else { input.stick[0] }) + input.pitch_bend).clamp(-1.0, 1.0));
        sh.modw.set(input.stick[1].max(input.mod_wheel).clamp(0.0, 1.0));
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        if input.stick_click {
            self.adjust(Row::P(P_CRT), 1, false);
            self.say(format!("LOOK: {}", self.show(P_CRT)));
        }
        if self.menu {
            if input.navigation_steps != 0 {
                let n = ROWS.len() as i32;
                self.focus = (self.focus as i32 + input.navigation_steps.signum()).rem_euclid(n) as usize;
            }
            let r = self.row();
            if input.nav_select {
                if self.last_select < 40 {
                    for &q in ROWS.iter() {
                        self.reset(q);
                    }
                    self.say("EVERYTHING BACK TO ITS DEFAULT");
                } else {
                    self.reset(r);
                    self.say("BACK TO ITS DEFAULT");
                }
                self.last_select = 0;
            }
            if input.dial1() != 0 {
                self.adjust(r, input.dial1(), true);
            }
            if input.dial2() != 0 {
                self.adjust(r, input.dial2(), false);
            }
        } else {
            if input.dial2() != 0 {
                let v = (self.view() as i32 + input.dial2().signum()).rem_euclid(NVIEWS as i32) as usize;
                self.set_view(v);
            }
            if input.dial1() != 0 {
                self.adjust(Row::P(P_CHORD), input.dial1().signum(), false);
                self.say(format!("CHORD: {}", self.show(P_CHORD)));
            }
            if input.navigation_steps != 0 {
                self.adjust(Row::P(P_VOICE), -input.navigation_steps.signum(), false);
                self.say(self.show(P_VOICE));
            }
            if input.nav_select {
                self.adjust(Row::P(P_THEME), 1, false);
            }
        }
        self.last_select = self.last_select.saturating_add(1);
    }

    pub fn paint(&mut self) -> Vec<u8> {
        let mut c = Canvas::new(W as usize, H as usize);
        c.fill(BG);
        let th = self.theme();
        if self.menu {
            let texts = self.page_texts();
            let rows: Vec<crate::ui_kit::SheetRow> = texts.iter().map(|r| crate::ui_kit::SheetRow { label: &r.label, value: &r.value, frac: r.frac }).collect();
            let (a, _) = PAGES[self.page()];
            let page_words = format!("PAGE {}/{}", self.page() + 1, PAGES.len());
            crate::ui_kit::sheet(
                &mut c,
                &crate::ui_kit::Sheet {
                    sub: "CHIPSET  \u{b7}",
                    name: PAGE_TITLES[self.page()],
                    accent: th.accent,
                    rows: &rows,
                    focus: self.focus - a,
                    page: self.page(),
                    pages: PAGES.len(),
                    status: &self.status,
                    words: [&page_words, "PRESETS", "RELEASE", "CLOSE"],
                },
            );
            return c.px;
        }
        let view = self.view();
        match view {
            0 => strip(&mut c, &self.live, &th),
            1 => play(&mut c, &self.live, &self.vis, &th),
            2 => wave(&mut c, &self.live, &self.vis, &th),
            3 => macros_view(&mut c, &self.live, &th, self.mac_instr, self.mac_line, self.mac_mode),
            _ => spectrum(&mut c, &self.live, &self.vis, &th),
        }
        if view != 2 && view != 3 {
            crt(&mut c, self.sh.get(P_CRT), self.vis.t);
        }
        let voice = voices::voice(self.sh.get(P_VOICE)).name.to_uppercase();
        let chord = if self.sh.get(P_CHORD) > 0 { format!("  \u{b7}  CHORD {}", self.show(P_CHORD)) } else { String::new() };
        let info = format!("{}  \u{b7}  {} {}{}", self.show(P_VOICING), self.show(P_ROOT), self.show(P_SCALE), chord);
        let mut flags: Vec<&str> = Vec::new();
        if !self.armed {
            flags.push("DISARMED");
        }
        if self.sh.get(P_ALIAS) == 1 && view != 4 {
            // (the spectrum says RAW itself)
            flags.push("RAW");
        }
        paint_bars(&mut c, &th, &Bars { view, voice: &voice, info: &info, status: &self.status, flags: &flags, keys: self.sh.get(P_KEYS).max(0) as usize });
        c.px
    }

    pub fn lights(&self) -> [crate::led_output::PadColor; 16] {
        use crate::led_output::PadColor;
        let mut out = [PadColor::Off; 16];
        let mask = ScaleMask::new(self.sh.get(P_SCALE), self.sh.get(P_ROOT));
        let root = self.sh.get(P_ROOT);
        for i in 0..16 {
            let n = self.pad_note_of(i);
            let held = self.sh.keys[(n.clamp(0, 127)) as usize].load(Relaxed) > 0;
            out[i] = if held {
                PadColor::Green
            } else if self.sh.get(P_KEYS) != 2 && (n - root).rem_euclid(12) == 0 && mask.has(n) {
                PadColor::Blue
            } else {
                PadColor::Off
            };
        }
        out
    }

    /// Lets go of everything: touches, pads, keys, and any note ringing.
    fn let_go(&mut self) {
        self.grab = Grab::None;
        self.down = false;
        self.touch_note = None;
        self.pad_note = [None; 16];
        self.sh.lift_all();
        self.sh.bend.set(0.0);
        self.sh.modw.set(0.0);
        self.sh.panic.fetch_add(1, Relaxed);
    }

    // ------------------------------------------------------------------ the preset's extras (what the table can't hold)

    fn extras(&self) -> Vec<Param> {
        let w = self.sh.edit.wave_table();
        let hex: String = w.iter().map(|v| std::char::from_digit(*v as u32, 16).unwrap_or('0')).collect();
        let mut v = vec![Param { label: "Wave table".into(), value: hex, norm: None }];
        for i in 0..INSTRS {
            for k in 0..MACROS {
                v.push(Param { label: format!("Macro {} {}", INSTR_NAMES[i], MACRO_NAMES[k]), value: self.sh.edit.macro_of(i, k).to_text(), norm: None });
            }
        }
        v
    }

    fn restore_extras(&mut self, saved: &[Param]) -> bool {
        let mut any = false;
        for s in saved {
            if s.label == "Wave table" && s.value.len() == 32 {
                let mut w = [0u8; 32];
                for (i, ch) in s.value.chars().enumerate().take(32) {
                    w[i] = ch.to_digit(16).unwrap_or(0) as u8;
                }
                self.sh.edit.set_wave(&w);
                any = true;
            } else if let Some(rest) = s.label.strip_prefix("Macro ") {
                for i in 0..INSTRS {
                    for k in 0..MACROS {
                        if rest == format!("{} {}", INSTR_NAMES[i], MACRO_NAMES[k]) {
                            self.sh.edit.put_macro(i, k, &Macro::from_text(&s.value, k));
                            any = true;
                        }
                    }
                }
            }
        }
        any
    }
}

impl App for ChipsetApp {
    fn instance_params(&self) -> Vec<Param> {
        let mut v = self.sh.t.params(&[P_VIEW], |i| self.show(i));
        v.extend(self.extras());
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        let keep = self.sh.get(P_VIEW);
        self.sh.t.restore(saved);
        self.sh.t.set(P_VIEW, keep);
        // the voice the settings name, then whatever the patch carries over it
        self.sh.load_voice();
        self.restore_extras(saved);
        self.sh.lift_all();
    }
    fn take_preset_request(&mut self) -> bool {
        std::mem::take(&mut self.preset_request)
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn supports_pad_lock(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn on_exit(&mut self) {
        self.let_go();
        self.menu = false;
    }
    fn on_performance_blur(&mut self) {
        self.let_go();
    }
    fn needs_background_audio(&self) -> bool {
        self.route.external() && self.sh.keys.iter().any(|k| k.load(Relaxed) > 0)
    }
    fn hint(&self) -> String {
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT RESETS \u{B7} R1 CLOSES".into()
        } else {
            "PADS PLAY \u{B7} \u{25C0}\u{25B6} VIEW \u{B7} \u{2191}\u{2193} VOICE \u{B7} L1+\u{25C0}\u{25B6} CHORD \u{B7} CLICK LOOK \u{B7} R1 SETTINGS".into()
        }
    }
    fn silence(&mut self) {
        self.let_go();
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        let on_snap = self.layout.is_snap();
        let px = if on_snap { self.paint_snap() } else { self.paint() };
        let (w, h) = if on_snap { (snap::SNAP_W, snap::SNAP_H) } else { (W, H) };
        SlintExtra::Screen(ScreenExtra { frame_rgba: px, width: w as u32, height: h as u32 })
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.list().into_iter().map(|r| (self.label(r), self.value(r), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let mut shapes: Vec<RowShape> = self
            .list()
            .iter()
            .map(|r| match r {
                Row::P(i) => {
                    let d = &DEFS[*i];
                    if d.max - d.min < 2 || is_choice(*i) {
                        self.sh.t.choice(*i)
                    } else {
                        self.sh.t.slider(*i)
                    }
                }
                _ => RowShape::from_text(&self.value(*r), false),
            })
            .collect();
        crate::app::place_route_shapes(&mut shapes, &self.slint_rows(), &self.route.labelled_shapes());
        shapes
    }
    fn slint_selected(&self) -> usize {
        let r = ROWS[self.focus.min(ROWS.len() - 1)];
        self.list().iter().position(|x| *x == r).unwrap_or(0)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(r) = self.list().get(index).copied() {
            if let Some(g) = ROWS.iter().position(|x| *x == r) {
                self.focus = g;
            }
            self.adjust(r, delta, delta.abs() > 1);
        }
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.lights()
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > STATUS_FRAMES {
                self.status.clear();
            }
        }
        if self.layout.is_snap() {
            crate::snap_input::SnapApp::snap_tick(self, &crate::snap_input::Keys::from_input(input));
        } else {
            self.handle(input);
        }
        let view = if self.layout.is_snap() { [0usize, 1, 4][self.snap.view % 3] } else { self.view() };
        self.live.read(&self.sh, view == 4, true);
        let live = &self.live;
        self.vis.update(live, view, 1.0 / 60.0);
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::new(0, 0, 0))).draw(fb).ok();
        let ink = Rgb565::new(10, 56, 24);
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, ink)).draw(fb).ok();
        let line = format!("{}  {}  {}", voices::voice(self.sh.get(P_VOICE)).name.to_uppercase(), self.show(P_KEYS), VIEWS[self.view()]);
        Text::new(&line, Point::new(16, 60), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, ink)).draw(fb).ok();
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(ChipsetProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
}

pub struct ChipsetProcessor {
    w: Wiring,
    eng: Box<Engine>,
    l: [f32; MAXB],
    r: [f32; MAXB],
    prev: [u8; 128],
}

impl ChipsetProcessor {
    pub fn new(w: Wiring) -> ChipsetProcessor {
        ChipsetProcessor { w, eng: Engine::new(48_000.0), l: [0.0; MAXB], r: [0.0; MAXB], prev: [0; 128] }
    }
}

impl AudioProcessor for ChipsetProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 || !sample_rate.is_finite() || sample_rate < 1000.0 {
            return;
        }
        self.eng.set_rate(sample_rate);
        let w = &self.w;
        let internal = if w.notes.external() { 0.0 } else { 1.0 };
        let master = (w.mix_level.get() + w.ext_mix_level.get()).clamp(0.0, 2.0) * internal;
        w.sh.cv[0].set(w.cv[0].get().clamp(-1.0, 1.0));
        w.sh.cv[1].set(w.cv[1].get().clamp(-1.0, 1.0));
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            self.eng.run_block(&self.w.sh, &mut self.l[..n], &mut self.r[..n]);
            for i in 0..n {
                let at = (done + i) * ch;
                if ch == 1 {
                    buffer[at] += (self.l[i] + self.r[i]) * 0.5 * master;
                } else {
                    buffer[at] += self.l[i] * master;
                    buffer[at + 1] += self.r[i] * master;
                }
                self.l[i] = (self.l[i] + self.r[i]) * 0.5;
            }
            if let Ok(mut b) = self.w.bus_mix.try_lock() {
                if done == 0 {
                    b.clear();
                }
                b.extend_from_slice(&self.l[..n]);
            }
            done += n;
        }
        // the held keys go to whatever instrument "Plays" names (and stop when the route comes back)
        let ext = self.w.notes.external();
        let armed = self.w.sh.armed.load(Relaxed);
        for n in 0..128usize {
            let v = if ext && armed { self.w.sh.keys[n].load(Relaxed) } else { 0 };
            if v > 0 && self.prev[n] == 0 {
                self.w.notes.note_on(n as u8, v);
            } else if v == 0 && self.prev[n] > 0 {
                self.w.notes.note_off(n as u8);
            }
            self.prev[n] = v;
        }
        let out = [self.w.sh.out.voct.get(), if self.w.sh.out.gate.load(Relaxed) { 1.0 } else { 0.0 }];
        for (s, v) in self.w.src.iter().zip(out) {
            if *s != usize::MAX {
                self.w.modbus.set_source(*s, v);
            }
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(ChipsetApp::new(ctx.get(), ctx.get(), ctx.get(), ctx.try_get()))
}
