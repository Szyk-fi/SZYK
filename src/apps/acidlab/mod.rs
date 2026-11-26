//! ACID LAB: a groovebox of two acid bass synths and a synthesised drum machine with two kits, a pattern
//! sequencer (8 banks x 8 patterns per part, 1 to 32 steps, swing), a song mode, a mixer with two aux buses, a
//! tempo-synced delay, a drive bus and a master compressor (with the kick as an optional key) and limiter.
//!
//! * `dsp.rs`: oscillator, ladder filter, bass voice, delay, drive, compressor, limiter.
//! * `drums.rs`: twelve drum voices in two kits, all synthesised.
//! * `pattern.rs`: patterns and song as atomics, edit operations, the text form.
//! * `params.rs`: the knobs. `engine.rs`: shared state and the audio-thread engine. `presets.rs`: sessions as
//!   presets and the patch-file state. `ui.rs`: the self-drawn 800x480 picture and its touch zones.
//!
//! The feature set was inspired by that class of instruments (two bass lines, a drum machine, a pattern and song
//! sequencer, a mixer and effects); every sound, table and picture here is original. See docs/ACID_LAB.md.

pub mod drums;
pub mod dsp;
pub mod engine;
pub mod params;
pub mod pattern;
pub mod presets;
pub mod ui;
pub mod wide;
#[cfg(test)]
mod preset_tests;
pub mod skin;
pub mod widgets;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod wide_tests;

use crate::app::{App, Input, Param, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::clock::{Clock, Transport, TransportMode};
use crate::display::FrameBuffer;
use crate::modbus::{GateJack, ModBus};
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::ui_kit::wide_kit::{Out, Phase, WideCore};
use engine::*;
use params::*;
use pattern::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use ui::{Act, Frame, Hit, Op, Ui, View, Zone, PH, PW};

struct Touch {
    zone: Zone,
    sx: f32,
    sy: f32,
    v0: f32,
}

pub struct AcidLabApp {
    pub(crate) sh: Arc<Shared>,
    modbus: Arc<ModBus>,
    routes: [NoteRoute; 3],
    notes: Option<[NoteOut; 3]>,
    pub(crate) src: [usize; N_OUT],
    run_jack: GateJack,
    run_was: bool,
    pub(crate) pre: presets::AcidPresets,
    pub(crate) ui: Ui,
    canvas: Canvas,
    undo: Option<PatSnap>,
    clip: Option<PatSnap>,
    seed: u64,
    prev_pad: [bool; 16],
    touch: Option<Touch>,
    status: String,
    status_age: f32,
    secs: f32,
    octave: i32,
    preset_req: bool,
    /// the wide canvas (true) or the old 800 x 480 picture (false, the Layout setting)
    pub(crate) wide_on: bool,
    core: WideCore,
    /// the panel the rest picture shows
    at: usize,
    wide_tap: Option<(usize, f32)>,
}

fn save_dir() -> std::path::PathBuf {
    let root = crate::util::saves_dir();
    root.join(crate::util::instance::save_key(ID))
}

impl AcidLabApp {
    pub fn new(modbus: Arc<ModBus>, bus: Option<Arc<NoteBus>>, clock: Arc<Clock>) -> Self {
        let mut a = Self::with_dir(modbus, bus, clock, save_dir());
        a.wide_on = true;
        a
    }

    pub fn with_dir(modbus: Arc<ModBus>, bus: Option<Arc<NoteBus>>, clock: Arc<Clock>, dir: std::path::PathBuf) -> Self {
        let transport = Arc::new(Transport::new(clock));
        let sh = Arc::new(Shared::new(&modbus, transport));
        let src = OUT_NAMES.map(|n| modbus.declare_source(ID, n).expect("mod bus has room for Acid Lab"));
        let names = ["Acid Lab Bass 1", "Acid Lab Bass 2", "Acid Lab Drums"];
        let mut routes = Vec::new();
        let mut outs = Vec::new();
        for n in names {
            let (r, o) = NoteRoute::new(bus.clone(), n, ID, true);
            routes.push(r);
            outs.push(o);
        }
        let run_jack = GateJack::register(&modbus, MOD_IN_RUN);
        let mut pre = presets::AcidPresets::new(Arc::clone(&sh), dir);
        crate::app::PresetSource::init(&mut pre);
        let [r0, r1, r2]: [NoteRoute; 3] = routes.try_into().ok().expect("three routes");
        let [o0, o1, o2]: [NoteOut; 3] = outs.try_into().ok().expect("three outputs");
        AcidLabApp {
            sh,
            modbus,
            routes: [r0, r1, r2],
            notes: Some([o0, o1, o2]),
            src,
            run_jack,
            run_was: false,
            pre,
            ui: Ui::new(),
            canvas: Canvas::new(PW, PH),
            undo: None,
            clip: None,
            seed: 0x51_AC1D,
            prev_pad: [false; 16],
            touch: None,
            status: String::new(),
            status_age: 0.0,
            secs: 0.0,
            octave: 0,
            preset_req: false,
            wide_on: false,
            core: WideCore::new(),
            at: 0,
            wide_tap: None,
        }
    }

    pub fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.sh)
    }

    fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0.0;
    }

    fn part(&self) -> usize {
        self.ui.view.part().unwrap_or(0)
    }

    fn next_seed(&mut self) -> u64 {
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.seed >> 8
    }

    /// Remembers the pattern as it is, so UNDO can bring it back.
    fn save_undo(&mut self, part: usize) {
        let pat = self.sh.cur_pat(part);
        self.undo = Some(self.sh.pats.snap(part, pat));
    }

    fn undo_now(&mut self) {
        let Some(snap) = self.undo.take() else {
            self.say("NOTHING TO UNDO");
            return;
        };
        let (part, pat) = match &snap {
            PatSnap::Bass { part, pat, .. } => (*part, *pat),
            PatSnap::Drums { pat, .. } => (2, *pat),
        };
        // undo is its own undo: pressing it again brings the edit back
        let now = self.sh.pats.snap(part, pat);
        self.sh.pats.restore(&snap);
        self.undo = Some(now);
        self.say("UNDONE");
    }

    fn cursor(&self) -> usize {
        let part = self.part();
        let len = self.sh.pats.len(part, self.sh.cur_pat(part));
        self.ui.cursor[part].min(len - 1)
    }

    fn set_cursor(&mut self, part: usize, s: usize) {
        let len = self.sh.pats.len(part, self.sh.cur_pat(part));
        let s = s.min(len - 1);
        self.ui.cursor[part] = s;
        self.ui.page = s / PAGE;
    }

    fn default_note(&self, part: usize) -> u8 {
        let pat = self.sh.cur_pat(part);
        (0..MAX_STEPS).filter_map(|i| {
            let s = self.sh.pats.bass(part, pat, i);
            (s.kind == Kind::Note).then_some(s.note)
        }).min().unwrap_or(if part == 0 { 36 } else { 48 })
    }

    /// Edits the selected bass step. `f` gets the step (made a note if it was not one, unless `keep`).
    fn edit_bass(&mut self, f: impl FnOnce(&mut BassStep), make_note: bool) {
        let part = self.part();
        if part > 1 {
            return;
        }
        let pat = self.sh.cur_pat(part);
        let s = self.cursor();
        self.save_undo(part);
        let mut st = self.sh.pats.bass(part, pat, s);
        if make_note && st.kind != Kind::Note {
            st = BassStep::note(self.default_note(part));
        }
        f(&mut st);
        self.sh.pats.set_bass(part, pat, s, st);
        if st.kind == Kind::Note {
            self.sh.audition_bass(part, (st.note as i32 + self.sh.pats.xpose(part, pat)).clamp(0, 127) as u8, st.accent);
        }
    }

    fn toggle_hit(&mut self, v: usize, s: usize) {
        let pat = self.sh.cur_pat(2);
        self.save_undo(2);
        let mut h = self.sh.pats.hit(pat, s, v);
        h.on = !h.on;
        if !h.on {
            h.accent = false;
            h.flam = false;
        } else {
            self.sh.audition_drum(v, false);
        }
        self.sh.pats.set_hit(pat, s, v, h);
    }

    fn op(&mut self, op: Op) {
        let part = self.part();
        let pat = self.sh.cur_pat(part);
        let sh = Arc::clone(&self.sh);
        match op {
            Op::NoteDown | Op::NoteUp | Op::OctDown | Op::OctUp => {
                let d = match op {
                    Op::NoteDown => -1,
                    Op::NoteUp => 1,
                    Op::OctDown => -12,
                    _ => 12,
                };
                self.edit_bass(|s| s.note = (s.note as i32 + d).clamp(NOTE_LO as i32, NOTE_HI as i32) as u8, true);
            }
            Op::Accent => {
                if part == 2 {
                    let (v, s) = (self.ui.voice, self.cursor());
                    self.save_undo(2);
                    let mut h = sh.pats.hit(pat, s, v);
                    h.on = true;
                    h.accent = !h.accent;
                    sh.pats.set_hit(pat, s, v, h);
                    sh.audition_drum(v, h.accent);
                } else {
                    self.edit_bass(|s| s.accent = !s.accent, true);
                }
            }
            Op::Slide => self.edit_bass(|s| s.slide = !s.slide, true),
            Op::Tie => {
                let cur = sh.pats.bass(part.min(1), pat, self.cursor());
                self.edit_bass(|s| *s = if cur.kind == Kind::Tie { BassStep::REST } else { BassStep { kind: Kind::Tie, ..BassStep::REST } }, false);
            }
            Op::Rest => self.edit_bass(|s| *s = BassStep::REST, false),
            Op::VoiceDown => self.ui.voice = (self.ui.voice + NV - 1) % NV,
            Op::VoiceUp => self.ui.voice = (self.ui.voice + 1) % NV,
            Op::StepOn => {
                let (v, s) = (self.ui.voice, self.cursor());
                self.toggle_hit(v, s);
            }
            Op::Flam => {
                let (v, s) = (self.ui.voice, self.cursor());
                self.save_undo(2);
                let mut h = sh.pats.hit(pat, s, v);
                h.on = true;
                h.flam = !h.flam;
                sh.pats.set_hit(pat, s, v, h);
                sh.audition_drum(v, h.accent);
            }
            Op::Audition => sh.audition_drum(self.ui.voice, false),
            Op::Copy => {
                self.clip = Some(sh.pats.snap(part, pat));
                self.say(format!("COPIED {}", pat_name(pat)));
            }
            Op::Paste => {
                let Some(mut c) = self.clip.clone() else {
                    self.say("NOTHING COPIED");
                    return;
                };
                let ok = match &mut c {
                    PatSnap::Bass { part: p, pat: q, .. } if part < 2 => {
                        *p = part;
                        *q = pat;
                        true
                    }
                    PatSnap::Drums { pat: q, .. } if part == 2 => {
                        *q = pat;
                        true
                    }
                    _ => false,
                };
                if !ok {
                    self.say("CLIPBOARD IS FROM ANOTHER PART KIND");
                    return;
                }
                self.save_undo(part);
                sh.pats.restore(&c);
                self.say(format!("PASTED INTO {}", pat_name(pat)));
            }
            Op::Clear => {
                self.save_undo(part);
                sh.pats.clear(part, pat);
                self.say(format!("CLEARED {}", pat_name(pat)));
            }
            Op::ShiftLeft | Op::ShiftRight => {
                self.save_undo(part);
                sh.pats.shift(part, pat, if op == Op::ShiftLeft { -1 } else { 1 });
            }
            Op::Random => {
                self.save_undo(part);
                let seed = self.next_seed();
                if part < 2 {
                    let root = self.default_note(part).clamp(30, 50);
                    sh.pats.randomise_bass(part, pat, seed, root);
                } else {
                    sh.pats.randomise_drums(pat, seed);
                }
                self.say("RANDOMISED");
            }
            Op::Mutate => {
                self.save_undo(part);
                let seed = self.next_seed();
                sh.pats.mutate(part, pat, seed);
                self.say("MUTATED");
            }
            Op::Undo => self.undo_now(),
            Op::XposeDown | Op::XposeUp => {
                if part < 2 {
                    sh.pats.set_xpose(part, pat, sh.pats.xpose(part, pat) + if op == Op::XposeUp { 1 } else { -1 });
                }
            }
            Op::LenDown | Op::LenUp => {
                self.save_undo(part);
                let n = sh.pats.len(part, pat) as i32 + if op == Op::LenUp { 1 } else { -1 };
                sh.pats.set_len(part, pat, n.clamp(1, MAX_STEPS as i32) as usize);
                let c = self.ui.cursor[part];
                self.set_cursor(part, c);
            }
            Op::Page => {
                if sh.pats.len(part, pat) > PAGE {
                    self.ui.page = 1 - self.ui.page.min(1);
                    let c = self.ui.cursor[part];
                    if c / PAGE != self.ui.page {
                        self.set_cursor(part, self.ui.page * PAGE);
                    }
                }
            }
            Op::Rec => {
                self.ui.rec = !self.ui.rec;
                self.say(if self.ui.rec { "RECORD ON: PLAY THE PADS" } else { "RECORD OFF" });
            }
            Op::SongAdd => {
                let s = Section { pats: [sh.cur_pat(0) as u8, sh.cur_pat(1) as u8, sh.cur_pat(2) as u8], reps: 1, tempo: 0 };
                if sh.song.push(s) {
                    self.ui.song_row = sh.song.len() - 1;
                } else {
                    self.say("SONG IS FULL (64)");
                }
            }
            Op::SongInsert => {
                let at = self.ui.song_row.min(sh.song.len());
                let s = if sh.song.len() > 0 { sh.song.get(at.min(sh.song.len() - 1)) } else { Section::default() };
                if !sh.song.insert(at, s) {
                    self.say("SONG IS FULL (64)");
                }
            }
            Op::SongDelete => {
                if sh.song.remove(self.ui.song_row) {
                    self.ui.song_row = self.ui.song_row.min(sh.song.len().saturating_sub(1));
                }
            }
            Op::SongDup => {
                let at = self.ui.song_row;
                if at < sh.song.len() {
                    let s = sh.song.get(at);
                    if sh.song.insert(at + 1, s) {
                        self.ui.song_row = at + 1;
                    } else {
                        self.say("SONG IS FULL (64)");
                    }
                }
            }
            Op::SongPlayFrom => {
                if sh.song.len() == 0 {
                    self.say("ADD A SECTION FIRST");
                } else {
                    sh.start_sec.store(self.ui.song_row as u32, Relaxed);
                    sh.song_mode.store(1, Relaxed);
                    sh.clock.start();
                    self.say(format!("PLAYING FROM SECTION {}", self.ui.song_row + 1));
                }
            }
            Op::SongLoop => {
                let on = sh.song.loop_on.load(Relaxed) == 0;
                sh.song.loop_on.store(on as u32, Relaxed);
                if on && sh.song.loop_b.load(Relaxed) < sh.song.loop_a.load(Relaxed) {
                    sh.song.loop_b.store(sh.song.loop_a.load(Relaxed), Relaxed);
                }
            }
            Op::SongLoopA => {
                sh.song.loop_a.store(self.ui.song_row as u32, Relaxed);
                if sh.song.loop_b.load(Relaxed) < self.ui.song_row as u32 {
                    sh.song.loop_b.store(self.ui.song_row as u32, Relaxed);
                }
            }
            Op::SongLoopB => {
                sh.song.loop_b.store(self.ui.song_row as u32, Relaxed);
                if sh.song.loop_a.load(Relaxed) > self.ui.song_row as u32 {
                    sh.song.loop_a.store(self.ui.song_row as u32, Relaxed);
                }
            }
            Op::FieldDown => self.song_field(-1),
            Op::FieldUp => self.song_field(1),
            Op::ScrollUp => self.ui.song_scroll = self.ui.song_scroll.saturating_sub(1),
            Op::ScrollDown => self.ui.song_scroll = (self.ui.song_scroll + 1).min(sh.song.len().saturating_sub(8)),
        }
    }

    fn song_field(&mut self, d: i32) {
        let sh = Arc::clone(&self.sh);
        let i = self.ui.song_row;
        if i >= sh.song.len() {
            return;
        }
        let mut s = sh.song.get(i);
        match self.ui.song_field {
            f @ 0..=2 => s.pats[f] = (s.pats[f] as i32 + d).rem_euclid(N_PAT as i32) as u8,
            3 => s.reps = (s.reps as i32 + d).clamp(1, REPS_MAX as i32) as u8,
            _ => {
                let t = s.tempo as i32;
                s.tempo = if t == 0 {
                    if d > 0 { 120 } else { 0 }
                } else {
                    let n = t + d * 1;
                    if n < 40 { 0 } else { n.min(300) as u16 }
                };
            }
        }
        sh.song.set(i, s);
    }

    fn keep_row_visible(&mut self) {
        let r = self.ui.song_row;
        if r < self.ui.song_scroll {
            self.ui.song_scroll = r;
        } else if r >= self.ui.song_scroll + 8 {
            self.ui.song_scroll = r + 1 - 8;
        }
    }

    fn do_hit(&mut self, z: Zone, x: f32, y: f32) -> Touch {
        let mut t = Touch { zone: z, sx: x, sy: y, v0: 0.0 };
        let sh = Arc::clone(&self.sh);
        let part = self.part();
        match z.hit {
            Hit::Tab(v) => {
                self.ui.view = v;
                self.ui.focus = 0;
                self.ui.page = 0;
            }
            Hit::Play => sh.clock.toggle(),
            Hit::TempoStep(d) => sh.set_tempo((sh.tempo() + d as f32).round()),
            Hit::TempoDrag => t.v0 = sh.tempo(),
            Hit::Mode => {
                let on = !sh.is_song();
                sh.song_mode.store(on as u32, Relaxed);
                if on && sh.song.len() == 0 {
                    self.say("SONG IS EMPTY: ADD SECTIONS ON THE SONG PAGE");
                }
            }
            Hit::Presets => self.preset_req = true,
            Hit::Bank(i) => {
                let p = sh.cur_pat(part.min(2));
                sh.cur[part].store(((i * N_SLOT) + p % N_SLOT) as u32, Relaxed);
                self.ui.page = 0;
            }
            Hit::Slot(i) => {
                let p = sh.cur_pat(part);
                sh.cur[part].store(((p / N_SLOT) * N_SLOT + i) as u32, Relaxed);
                self.ui.page = 0;
            }
            Hit::Cell(s) => {
                self.ui.cursor[part] = s;
                let pat = sh.cur_pat(part);
                let st = sh.pats.bass(part, pat, s);
                if st.kind == Kind::Note {
                    sh.audition_bass(part, (st.note as i32 + sh.pats.xpose(part, pat)).clamp(0, 127) as u8, st.accent);
                }
                self.ui.focus = 0;
            }
            Hit::DrumCell(v, s) => {
                self.ui.voice = v;
                self.ui.cursor[2] = s;
                self.toggle_hit(v, s);
            }
            Hit::DrumVoice(v) => {
                self.ui.voice = v;
                sh.audition_drum(v, false);
            }
            Hit::Dial(p) => {
                if let Some(i) = self.ui.items.iter().position(|a| *a == Act::Param(p)) {
                    self.ui.focus = i;
                }
                t.v0 = sh.n(p);
            }
            Hit::Fader(p) => {
                if let Some(i) = self.ui.items.iter().position(|a| *a == Act::Param(p)) {
                    self.ui.focus = i;
                }
                self.fader_to(p, z.r, y);
            }
            Hit::Pick(p, i) => sh.set(p, pick_norm(p, i)),
            Hit::Toggle(p) => {
                let k = (sh.pick(p) + 1) % steps(p);
                sh.set(p, pick_norm(p, k));
            }
            Hit::Op(op) => self.op(op),
            Hit::Route(p) => {
                self.routes[p].step(1);
                if let Some(i) = self.ui.items.iter().position(|a| *a == Act::Route(p)) {
                    self.ui.focus = i;
                }
            }
            Hit::SongCell(i, f) => {
                self.ui.song_row = i;
                if f < 5 {
                    self.ui.song_field = f;
                }
                self.keep_row_visible();
            }
        }
        t
    }

    fn fader_to(&mut self, p: usize, r: ui::Rect, y: f32) {
        let n = 1.0 - ((y - r.y as f32 - 14.0) / (r.h as f32 - 28.0)).clamp(0.0, 1.0);
        self.sh.set(p, n);
    }

    fn touch_down(&mut self, x: f32, y: f32) {
        let Some(z) = self.ui.hit(x, y) else {
            self.touch = None;
            return;
        };
        let t = self.do_hit(z, x, y);
        self.touch = Some(t);
    }

    fn touch_move(&mut self, x: f32, y: f32) {
        let Some(t) = self.touch.as_ref() else { return };
        let (zone, sx, sy, v0) = (t.zone, t.sx, t.sy, t.v0);
        match zone.hit {
            Hit::Dial(p) => self.sh.set(p, (v0 + (sy - y) / 170.0).clamp(0.0, 1.0)),
            Hit::Fader(p) => self.fader_to(p, zone.r, y),
            Hit::TempoDrag => self.sh.set_tempo((v0 + (x - sx) / 3.0).round()),
            _ => {}
        }
    }

    // ---- hardware
    fn quantised_step(&self, part: usize) -> usize {
        let pat = self.sh.cur_pat(part);
        let len = self.sh.pats.len(part, pat);
        let s = self.sh.step[part].load(Relaxed);
        if s == NONE {
            return 0;
        }
        let late = self.sh.phase.get() >= 0.5;
        (s as usize + late as usize) % len
    }

    fn pad(&mut self, k: usize, accent: bool) {
        let part = self.part();
        let sh = Arc::clone(&self.sh);
        let running = sh.clock.running();
        let pat = sh.cur_pat(part.min(2));
        match self.ui.view {
            View::Bass1 | View::Bass2 => {
                let note = (36 + 12 * self.octave + crate::pad_order::rank(k) as i32).clamp(NOTE_LO as i32, NOTE_HI as i32) as u8;
                sh.audition_bass(part, (note as i32 + sh.pats.xpose(part, pat)).clamp(0, 127) as u8, accent);
                let target = if running && self.ui.rec {
                    Some(self.quantised_step(part))
                } else if !running {
                    Some(self.cursor())
                } else {
                    None
                };
                if let Some(s) = target {
                    self.save_undo(part);
                    let mut st = BassStep::note(note);
                    st.accent = accent;
                    sh.pats.set_bass(part, pat, s, st);
                    if !running {
                        let len = sh.pats.len(part, pat);
                        self.set_cursor(part, (s + 1) % len);
                    }
                }
            }
            View::Drums => {
                if k < NV {
                    self.ui.voice = k;
                    sh.audition_drum(k, accent);
                    let target = if running && self.ui.rec {
                        Some(self.quantised_step(2))
                    } else if !running {
                        Some(self.cursor())
                    } else {
                        None
                    };
                    if let Some(s) = target {
                        self.save_undo(2);
                        sh.pats.set_hit(pat, s, k, Hit2 { on: true, accent, flam: false });
                        if !running {
                            let len = sh.pats.len(2, pat);
                            self.set_cursor(2, (s + 1) % len);
                        }
                    }
                } else {
                    match k {
                        12 => self.op(Op::Accent),
                        13 => self.op(Op::Undo),
                        14 => self.op(Op::Copy),
                        _ => self.op(Op::Paste),
                    }
                }
            }
            _ => {}
        }
    }

    fn edit_focus(&mut self, delta: i32, coarse: bool) {
        let sh = Arc::clone(&self.sh);
        let act = self.ui.items.get(self.ui.focus).copied();
        match act {
            Some(Act::Param(p)) => {
                let n = if let PKind::Pick(l) = defs()[p].kind {
                    let k = (sh.pick(p) as i32 + delta.signum()).clamp(0, l.len() as i32 - 1) as usize;
                    pick_norm(p, k)
                } else {
                    sh.n(p) + delta as f32 * if coarse { 0.1 } else { 0.02 }
                };
                sh.set(p, n);
            }
            Some(Act::Note) => {
                let d = delta.signum() * if coarse { 12 } else { 1 };
                self.edit_bass(|s| s.note = (s.note as i32 + d).clamp(NOTE_LO as i32, NOTE_HI as i32) as u8, true);
            }
            Some(Act::Route(p)) => self.routes[p].step(delta.signum()),
            Some(Act::SongField) => self.song_field(delta.signum()),
            None => {}
        }
    }

    // ---- the wide canvas
    fn routes_now(&self) -> [String; 3] {
        [self.routes[0].label(), self.routes[1].label(), self.routes[2].label()]
    }

    pub(crate) fn wide_ws(&self) -> Vec<crate::ui_kit::wide_kit::Wd<Hit>> {
        let routes = self.routes_now();
        wide::build(&wide::Model { sh: &self.sh, ui: &self.ui, routes: &routes, can_undo: self.undo.is_some(), has_clip: self.clip.is_some(), status: &self.status })
    }

    pub(crate) fn paint_wide(&mut self, view_x: i32) -> Vec<u8> {
        let routes = self.routes_now();
        {
            let frame = Frame { sh: &self.sh, routes: routes.clone(), can_undo: self.undo.is_some(), has_clip: self.clip.is_some(), secs: self.secs, status: &self.status };
            self.ui.advance(&frame);
        }
        let ws = wide::build(&wide::Model { sh: &self.sh, ui: &self.ui, routes: &routes, can_undo: self.undo.is_some(), has_clip: self.clip.is_some(), status: &self.status });
        let pc = wide::Paint { sh: &self.sh, ui: &self.ui, secs: self.secs };
        self.core.paint(&ws, view_x, &mut |c, r, id| wide::paint_custom(c, r, id, &pc))
    }

    pub(crate) fn pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        let ws = self.wide_ws();
        let (hit, out) = self.core.pointer_at(&ws, x, y, view_x);
        self.apply_wide(out);
        hit
    }

    fn apply_wide(&mut self, out: Out<Hit>) {
        match out {
            Out::None => {}
            Out::Act(h) => {
                self.do_hit(Zone { r: ui::Rect::default(), hit: h }, 0.0, 0.0);
            }
            Out::Set { id, t, idx, first } => {
                let again = first && self.wide_tap.map(|(p, at)| p == id && self.secs - at < 0.45).unwrap_or(false);
                if first {
                    self.wide_tap = Some((id, self.secs));
                    if let Some(i) = self.ui.items.iter().position(|a| *a == Act::Param(id)) {
                        self.ui.focus = i;
                    }
                }
                if again {
                    self.sh.set(id, defs()[id].def);
                    self.wide_tap = None;
                } else {
                    let res = wide::res_of(id);
                    let v = if idx >= 0 && res > 1 { idx as f32 / (res - 1) as f32 } else { t };
                    self.sh.set(id, v.clamp(0.0, 1.0));
                }
            }
            Out::Touch { id, fx, fy, phase } => {
                if id == wide::C_TEMPO {
                    if phase != Phase::Up {
                        self.sh.set_tempo((60.0 + fx.clamp(0.0, 1.0) * 140.0).round());
                    }
                } else if phase == Phase::Down {
                    let h = {
                        let routes = self.routes_now();
                        let m = wide::Model { sh: &self.sh, ui: &self.ui, routes: &routes, can_undo: self.undo.is_some(), has_clip: self.clip.is_some(), status: &self.status };
                        wide::touch_hit(&m, id, fx, fy)
                    };
                    if let Some(h) = h {
                        self.do_hit(Zone { r: ui::Rect::default(), hit: h }, 0.0, 0.0);
                    }
                }
            }
        }
    }

    /// The hardware's view of the panel on screen: the classic view the keys and knobs work on, and what the D-pad can sit on.
    fn wide_sync(&mut self) {
        let panel = self.core.current_panel(&wide::SPEC);
        self.ui.view = wide::view_of(panel);
        let ws = self.wide_ws();
        self.ui.items = wide::focus_items(&ws, panel);
        if self.ui.focus >= self.ui.items.len() {
            self.ui.focus = self.ui.items.len().saturating_sub(1);
        }
    }

    fn layout_row(&self) -> (String, String, bool) {
        ("Layout".to_string(), if self.wide_on { "Wide".to_string() } else { "Classic".to_string() }, false)
    }

    fn hint_text(&self) -> &'static str {
        match self.ui.view {
            View::Bass1 | View::Bass2 => "PADS NOTES - L1+PAD ACCENT - K1 STEP - K2 VALUE - K1 PRESS PLAY - R1 NEXT PAGE",
            View::Drums => "PADS 1-12 VOICES - K1 STEP - K2 VALUE - K1 PRESS PLAY - R1 NEXT PAGE",
            View::Mix => "DPAD ROW - K2 VALUE - K2 PRESS RESET - R1 NEXT PAGE",
            View::Fx => "DPAD ROW - K2 VALUE - L1 COARSE - R1 NEXT PAGE",
            View::Song => "DPAD ROW - K2 EDIT FIELD - K1 PRESS PLAY - R1 NEXT PAGE",
        }
    }

    fn paint(&mut self) {
        let routes = [self.routes[0].label(), self.routes[1].label(), self.routes[2].label()];
        let frame = Frame { sh: &self.sh, routes, can_undo: self.undo.is_some(), has_clip: self.clip.is_some(), secs: self.secs, status: &self.status };
        self.ui.paint(&mut self.canvas, &frame);
    }
}

type Hit2 = pattern::Hit;

impl App for AcidLabApp {
    fn instance_params(&self) -> Vec<Param> {
        let mut v = presets::snapshot_params(&self.sh);
        v.push(Param { label: crate::clock::TRANSPORT_LABEL.into(), value: self.sh.clock.mode().label().into(), norm: Some(self.sh.clock.mode().norm()) });
        let l = self.layout_row();
        v.push(Param { label: l.0, value: l.1, norm: None });
        v.extend(self.core.pan_params());
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        // the transport mode first: the tempo it restores belongs to the clock that mode picks
        if let Some(n) = saved.iter().find(|p| p.label == crate::clock::TRANSPORT_LABEL).and_then(|p| p.norm) {
            self.sh.clock.set_mode(TransportMode::from_norm(n));
        }
        presets::restore_params(&self.sh, saved);
        if let Some(l) = saved.iter().find(|p| p.label == "Layout") {
            self.wide_on = l.value != "Classic";
        }
        self.core.pan_restore(saved);
    }
    fn presets(&mut self) -> Option<&mut dyn crate::app::PresetSource> {
        Some(&mut self.pre)
    }
    fn take_preset_request(&mut self) -> bool {
        std::mem::take(&mut self.preset_req)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut r: Vec<(String, String, bool)> = Vec::new();
        // each part's Plays row, then the settings of the instrument it plays (empty for its own voices)
        for (i, n) in ["Plays Bass 1", "Plays Bass 2", "Plays Drums"].iter().enumerate() {
            r.push((n.to_string(), self.routes[i].label(), false));
            r.extend(self.routes[i].settings().into_iter().map(|s| (format!("  {}", s.label), s.value, false)));
        }
        r.push((crate::clock::TRANSPORT_LABEL.to_string(), self.sh.clock.mode().label().to_string(), false));
        r.push(("Tempo".to_string(), format!("{:.1}", self.sh.tempo()), false));
        r.push(("Song Mode".to_string(), if self.sh.is_song() { "SONG".into() } else { "PATTERN".into() }, false));
        r.extend((0..N_PARAMS).map(|i| (defs()[i].label.clone(), show(i, self.sh.n(i)), false)));
        r.push(self.layout_row());
        r.extend(self.core.pan.rows().into_iter().map(|(l, v)| (l.to_string(), v, false)));
        r
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape;
        let mut v: Vec<RowShape> = Vec::new();
        for i in 0..3 {
            let plays = self.routes[i].labelled_shapes().into_iter().find(|(l, _)| l == "Plays").map(|(_, s)| s);
            v.push(plays.unwrap_or(RowShape::choice(0, 1)));
            let shapes = self.routes[i].shapes();
            for (k, st) in self.routes[i].settings().iter().enumerate() {
                v.push(shapes.get(k).copied().unwrap_or_else(|| RowShape::from_text(&st.value, false)));
            }
        }
        v.push(RowShape::choice(self.sh.clock.mode().index(), 2));
        v.push(RowShape::Slider(((self.sh.tempo() - 40.0) / 260.0).clamp(0.0, 1.0)));
        v.push(RowShape::choice(self.sh.is_song() as usize, 2));
        for i in 0..N_PARAMS {
            let n = self.sh.n(i);
            v.push(match defs()[i].kind {
                PKind::Pick(l) => RowShape::choice(self.sh.pick(i), l.len()),
                _ => RowShape::Slider(n),
            });
        }
        v.push(RowShape::choice(self.wide_on as usize, 2));
        v.extend(self.core.pan_shapes());
        v
    }
    fn hint(&self) -> String {
        if self.wide_on { "PADS PLAY - SWIPE OR R1 FOR NEXT PANEL - HOLD A SLIDER FOR FINE - DOUBLE TAP RESETS".to_string() } else { self.hint_text().to_string() }
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        let n = self.instrument_settings().len();
        if index + 5 >= n {
            let k = index + 5 - n;
            if k == 0 {
                if delta != 0 {
                    self.wide_on = !self.wide_on;
                }
            } else {
                self.core.pan_adjust(k - 1, delta);
            }
        }
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        true
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.clock.running() || self.sh.out_peak.get() > 0.001
    }
    fn running(&self) -> Option<bool> {
        Some(self.sh.clock.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.sh.clock.running() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.sh.clock.toggle();
    }
    fn silence(&mut self) {
        self.sh.flush.store(1, Relaxed);
    }
    fn background_tick(&mut self) {
        // a gate on Run starts the groovebox's clock (the device's in Follow); letting it fall stops it
        let edge = self.run_jack.poll();
        let high = self.run_jack.gate();
        if edge {
            self.sh.clock.start();
        } else if self.run_was && !high {
            self.sh.clock.stop();
        }
        self.run_was = high;
    }
    fn tick(&mut self, input: &Input) {
        self.secs += 1.0 / 60.0;
        self.status_age += 1.0 / 60.0;
        if self.status_age > 4.0 {
            self.status.clear();
        }
        self.core.tick();
        if self.wide_on {
            self.wide_sync();
        }
        let l1 = input.shoulders[0];
        for k in 0..16 {
            if input.grid[k] && !self.prev_pad[k] {
                self.pad(k, l1);
            }
        }
        self.prev_pad = input.grid;
        if input.shoulder_press[1] && self.wide_on {
            self.core.next_panel(&wide::SPEC, true);
        } else if input.shoulder_press[1] {
            self.ui.view = self.ui.view.next();
            self.ui.focus = 0;
            self.ui.page = 0;
        }
        if input.knob1_press {
            self.sh.clock.toggle();
        }
        if input.stick_click {
            self.ui.rec = !self.ui.rec;
        }
        if input.navigation_steps != 0 && self.wide_on {
            // the D-pad walks the controls of the panel, and hops to the next panel when it runs off the end
            let n = self.ui.items.len() as i32;
            let f = self.ui.focus as i32 + input.navigation_steps.signum();
            if f < 0 || f >= n {
                self.core.want_hop(input.navigation_steps);
            } else {
                self.ui.focus = f as usize;
            }
        } else if input.navigation_steps != 0 {
            let n = self.ui.items.len().max(1) as i32;
            self.ui.focus = (self.ui.focus as i32 + input.navigation_steps.signum()).clamp(0, n - 1) as usize;
        }
        if input.knob2 != 0 {
            self.edit_focus(input.knob2, l1);
        }
        if input.knob1 != 0 {
            match self.ui.view.part() {
                Some(part) => {
                    let len = self.sh.pats.len(part, self.sh.cur_pat(part)) as i32;
                    let c = (self.ui.cursor[part] as i32 + input.knob1).rem_euclid(len) as usize;
                    self.set_cursor(part, c);
                }
                None => self.edit_focus(input.knob1, true),
            }
        }
        if input.knob2_press {
            if let Some(Act::Param(p)) = self.ui.items.get(self.ui.focus).copied() {
                self.sh.set(p, defs()[p].def);
            } else if self.ui.view.part().is_some() {
                self.op(Op::Accent);
            }
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use crate::display::{HEIGHT, WIDTH};
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        self.paint();
        let c = &self.canvas;
        let px = (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| (x, y))).map(|(x, y)| {
            let (sx, sy) = (x * PW as i32 / WIDTH as i32, y * PH as i32 / HEIGHT as i32);
            let i = ((sy * c.w + sx) * 4) as usize;
            Pixel(Point::new(x, y), Rgb565::new(c.px[i] >> 3, c.px[i + 1] >> 2, c.px[i + 2] >> 3))
        });
        let _ = fb.draw_iter(px);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.wide_on {
            if let Some(f) = self.core.take_focus() {
                self.at = f;
            }
            let at = self.at;
            return match crate::ui_kit::pan::rest_picture(self, at) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: self.canvas.px.clone(), width: PW as u32, height: PH as u32 })
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.touch = None;
        } else if self.touch.is_none() {
            self.touch_down(x, y);
        } else {
            self.touch_move(x, y);
        }
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.wide_on.then_some(&wide::SPEC)
    }
    fn paint_window(&mut self, view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        self.paint_wide(view_x)
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        self.pointer_wide(x, y, view_x)
    }
    fn focus_panel(&mut self) -> Option<usize> {
        self.core.take_focus()
    }
    fn take_panel_hop(&mut self) -> i32 {
        self.core.take_hop()
    }
    fn pan_settings(&self) -> crate::ui_kit::pan::PanSettings {
        self.core.pan
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let notes = self.notes.take()?;
        let w = Wiring { modbus: Arc::clone(&self.modbus), src: self.src };
        Some(Box::new(Processor { p: Proc::new(Arc::clone(&self.sh), w, notes, 48_000.0) }))
    }
}

struct Processor {
    p: Proc,
}

impl AudioProcessor for Processor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        self.p.process(buffer, channels, sample_rate);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(AcidLabApp::new(ctx.get(), ctx.try_get(), Clock::shared()))
}
