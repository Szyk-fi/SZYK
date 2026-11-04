//! The UI-thread side: the project as plain data, every edit (each one pushes
//! to `Shared` so the audio thread hears it at once), undo and redo, the
//! pattern clipboard, one-press algorithms, snapshots, sections and the song,
//! recording intake and tempo. The screen and the tests both go through here.

use super::fx::Rng;
use super::model::*;
use super::shared::Shared;
use crate::clock::Clock;
use std::sync::Arc;
use std::time::Instant;

const UNDO_MAX: usize = 64;

#[derive(Clone, Debug)]
enum Undo {
    Pat(usize, usize, PatData),
    Fx(usize, [Slot; SLOTS]),
    Cfg(usize, TrackCfg),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Algo {
    Invert,
    Reverse,
    Shuffle,
    Walk,
    VelUp,
    VelDown,
    Humanise,
    Double,
    Thin,
    OctUp,
    OctDown,
    Chance(u8),
    Euclid { k: u8, n: u8, rot: u8, key: u8 },
}

pub const ALGOS: [(&str, Algo); 12] = [
    ("INVERT", Algo::Invert),
    ("REVERSE", Algo::Reverse),
    ("SHUFFLE", Algo::Shuffle),
    ("WALK", Algo::Walk),
    ("VEL UP", Algo::VelUp),
    ("VEL DN", Algo::VelDown),
    ("HUMANISE", Algo::Humanise),
    ("DOUBLE", Algo::Double),
    ("THIN", Algo::Thin),
    ("OCT +", Algo::OctUp),
    ("OCT -", Algo::OctDown),
    ("CHANCE 60", Algo::Chance(60)),
];

pub struct Ctl {
    pub p: Project,
    pub sh: Arc<Shared>,
    pub clock: Arc<Clock>,
    pub sel: usize,
    /// The pattern each track is being edited in (not necessarily the playing one).
    pub ed: [u8; TRACKS],
    undo: Vec<Undo>,
    redo: Vec<Undo>,
    pub clip: Option<PatData>,
    pub status: String,
    pub dirty: bool,
    rec_tail: u32,
    /// 0 off, then the grids in `REC_Q`.
    pub rec_quant: u8,
    rec_cleared: bool,
    pub auto_rec: bool,
    pub auto_lane: usize,
    taps: Vec<Instant>,
    pub rng: Rng,
    pub euclid: (u8, u8, u8),
    pub scale_lock: bool,
    /// The note output route of every track (shared with the patch map) and the bus that names them.
    pub routes: Vec<Arc<std::sync::atomic::AtomicUsize>>,
    pub notes: Option<Arc<crate::note_bus::NoteBus>>,
    /// LOOPER layers: what each pass of the loop added, newest last (UNDO LAYER takes the last one off).
    pub layers: Vec<Layer>,
    layer_loops: u32,
}

/// One pass of a looper recording: the track and pattern it went into, the notes it added, and the notes
/// of the same tick and key they replaced.
#[derive(Clone, Debug, Default)]
pub struct Layer {
    pub track: usize,
    pub pat: usize,
    pub added: Vec<(Note, Option<Note>)>,
}

pub const REC_MODES: [&str; 3] = ["OVERDUB", "REPLACE", "LOOPER"];
pub const REC_Q: [(&str, i64); 5] = [("OFF", 0), ("1/32", 24), ("1/16", 48), ("1/8", 96), ("1/4", 192)];

impl Ctl {
    pub fn blank(sh: Arc<Shared>, clock: Arc<Clock>) -> Ctl {
        let p = Project::default();
        sh.write_project(&p);
        Ctl { p, sh, clock, sel: 0, ed: [0; TRACKS], undo: Vec::new(), redo: Vec::new(), clip: None, status: String::new(), dirty: false, rec_tail: 0, rec_quant: 0, rec_cleared: false, auto_rec: false, auto_lane: 0, taps: Vec::new(), rng: Rng(0x1234_5678), euclid: (5, 8, 0), scale_lock: false, routes: Vec::new(), notes: None, layers: Vec::new(), layer_loops: u32::MAX }
    }

    /// A first pattern or two so a fresh Loom has something to show and play.
    pub fn new(sh: Arc<Shared>, clock: Arc<Clock>) -> Ctl {
        let mut c = Ctl::blank(sh, clock);
        c.demo();
        c.dirty = false;
        c
    }

    fn demo(&mut self) {
        let line = [(0, 48), (3, 51), (6, 55), (8, 48), (10, 58), (12, 55), (14, 51)];
        for (i, k) in line {
            let mut n = Note::new(i * 48, 40, k + 12, 100);
            if i == 14 {
                n.cond = 2; // 2:2: only on the second loop
            }
            self.p.tracks[0].pats[0].notes.push(n);
        }
        self.p.tracks[1].cfg.kind = Kind::Drum;
        let d = &mut self.p.tracks[1].pats[0];
        for s in [0, 4, 8, 12] {
            d.notes.push(Note::new(s * 48, 24, 36, 110));
        }
        for s in [4, 12] {
            d.notes.push(Note::new(s * 48, 24, 38, 100));
        }
        for s in 0..16 {
            let mut n = Note::new(s * 48 + if s % 2 == 1 { 0 } else { 0 }, 12, 42, if s % 2 == 0 { 90 } else { 60 });
            if s % 4 == 3 {
                n.ratchet = 2;
            }
            d.notes.push(n);
        }
        self.p.tracks[2].pats[0].len = 12;
        for (i, k) in [60, 63, 67].iter().enumerate() {
            self.p.tracks[2].pats[0].notes.push(Note::new(i as u32 * 192, 96, *k, 80));
        }
        self.p.tracks[0].fx[0] = Slot { kind: 8, on: true, p: [0, 0, 0] };
        self.p.scale = 2;
        self.sh.write_project(&self.p);
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
    }

    // ----------------------------------------------------------- accessors

    pub fn pd(&self, t: usize, p: usize) -> &PatData {
        &self.p.tracks[t.min(TRACKS - 1)].pats[p.min(PATS - 1)]
    }

    pub fn cfg(&self, t: usize) -> &TrackCfg {
        &self.p.tracks[t.min(TRACKS - 1)].cfg
    }

    /// The pattern the engine is playing on track `t` right now.
    pub fn playing_pat(&self, t: usize) -> usize {
        self.sh.tr[t].cur.load(std::sync::atomic::Ordering::Relaxed).clamp(0, PATS as i32 - 1) as usize
    }

    pub fn queued_pat(&self, t: usize) -> Option<usize> {
        let q = self.sh.tr[t].queued.load(std::sync::atomic::Ordering::Relaxed);
        (q >= 0).then_some(q as usize)
    }

    pub fn edit_pat(&self) -> usize {
        self.ed[self.sel] as usize
    }

    // --------------------------------------------------------------- undo

    fn push_undo(&mut self, u: Undo) {
        self.undo.push(u);
        if self.undo.len() > UNDO_MAX {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub fn snapshot_pat(&mut self, t: usize, p: usize) {
        let u = Undo::Pat(t, p, self.pd(t, p).clone());
        self.push_undo(u);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn swap_in(&mut self, u: Undo) -> Undo {
        match u {
            Undo::Pat(t, p, d) => {
                let old = std::mem::replace(&mut self.p.tracks[t].pats[p], d);
                self.push_pat(t, p);
                Undo::Pat(t, p, old)
            }
            Undo::Fx(t, f) => {
                let old = self.p.tracks[t].fx;
                self.p.tracks[t].fx = f;
                self.push_fx(t);
                Undo::Fx(t, old)
            }
            Undo::Cfg(t, c) => {
                let old = self.p.tracks[t].cfg;
                self.p.tracks[t].cfg = c;
                self.push_cfg(t);
                Undo::Cfg(t, old)
            }
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(u) = self.undo.pop() else { return false };
        let r = self.swap_in(u);
        self.redo.push(r);
        self.dirty = true;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(u) = self.redo.pop() else { return false };
        let r = self.swap_in(u);
        self.undo.push(r);
        self.dirty = true;
        true
    }

    // ------------------------------------------------------------- pushes

    pub fn push_pat(&self, t: usize, p: usize) {
        self.sh.write_pat(t, p, &self.p.tracks[t].pats[p]);
    }

    fn push_fx(&self, t: usize) {
        for s in 0..SLOTS {
            self.sh.write_fx(t, s, &self.p.tracks[t].fx[s]);
        }
    }

    fn push_cfg(&self, t: usize) {
        self.sh.write_cfg(t, &self.p.tracks[t].cfg);
    }

    // -------------------------------------------------------------- notes

    /// Runs `f` on a pattern as one undo step.
    pub fn edit<F: FnOnce(&mut PatData)>(&mut self, t: usize, p: usize, f: F) {
        self.snapshot_pat(t, p);
        let pd = &mut self.p.tracks[t].pats[p];
        f(pd);
        pd.notes.truncate(CAP);
        self.push_pat(t, p);
    }

    /// Adds a note (replacing one at the same tick and key). Returns its index.
    pub fn add_note(&mut self, t: usize, p: usize, n: Note) -> Option<usize> {
        let mut idx = None;
        self.edit(t, p, |pd| {
            let max = pd.len_ticks() as u32;
            let mut n = n;
            n.tick = n.tick.min(max.saturating_sub(1));
            n.len = n.len.clamp(1, max.max(1));
            if let Some(i) = pd.notes.iter().position(|o| o.tick == n.tick && o.key == n.key) {
                pd.notes[i] = n;
                idx = Some(i);
            } else if pd.notes.len() < CAP {
                pd.notes.push(n);
                idx = Some(pd.notes.len() - 1);
            }
        });
        idx
    }

    pub fn remove_note(&mut self, t: usize, p: usize, i: usize) {
        if i < self.pd(t, p).notes.len() {
            self.edit(t, p, |pd| {
                pd.notes.remove(i);
            });
        }
    }

    /// Changes one note without an undo step (a drag takes its snapshot once).
    pub fn set_note_raw(&mut self, t: usize, p: usize, i: usize, n: Note) {
        let pd = &mut self.p.tracks[t].pats[p];
        if i < pd.notes.len() {
            let max = pd.len_ticks() as u32;
            let mut n = n;
            n.tick = n.tick.min(max.saturating_sub(1));
            n.len = n.len.clamp(1, max.max(1));
            n.key = n.key.min(127);
            pd.notes[i] = n;
            self.dirty = true;
            self.push_pat(t, p);
        }
    }

    /// Changes one note as its own undo step.
    pub fn update_note<F: FnOnce(&mut Note)>(&mut self, t: usize, p: usize, i: usize, f: F) {
        if let Some(mut n) = self.pd(t, p).notes.get(i).copied() {
            self.snapshot_pat(t, p);
            f(&mut n);
            n.ratchet = n.ratchet.clamp(1, 8);
            n.chance = n.chance.clamp(1, 100);
            n.cond = n.cond.min(COND_COUNT - 1);
            n.vel = n.vel.clamp(1, 127);
            n.utime = n.utime.clamp(-48, 47);
            self.set_note_raw(t, p, i, n);
        }
    }

    /// The note at a tick and key, if one covers it.
    pub fn note_at(&self, t: usize, p: usize, tick: u32, key: u8) -> Option<usize> {
        self.pd(t, p).notes.iter().position(|n| n.key == key && tick >= n.tick && tick < n.tick + n.len)
    }

    /// A pad on the step grid: toggles a note of `key` on that sixteenth.
    pub fn toggle_step(&mut self, t: usize, p: usize, step: usize, key: u8, vel: u8) -> bool {
        let tick = step as u32 * STEP as u32;
        if let Some(i) = self.pd(t, p).notes.iter().position(|n| n.key == key && n.tick == tick) {
            self.remove_note(t, p, i);
            false
        } else {
            let len = if self.cfg(t).kind == Kind::Drum { STEP as u32 / 2 } else { STEP as u32 };
            self.add_note(t, p, Note::new(tick, len, key, vel));
            true
        }
    }

    // ------------------------------------------------------------ patterns

    pub fn set_len(&mut self, t: usize, p: usize, steps: usize) {
        let steps = steps.clamp(1, MAX_STEPS) as u16;
        self.edit(t, p, |pd| {
            pd.len = steps;
            let max = steps as u32 * STEP as u32;
            pd.notes.retain(|n| n.tick < max);
            for n in &mut pd.notes {
                n.len = n.len.min(max - n.tick);
            }
            for a in &mut pd.auto {
                if !a.is_empty() {
                    a.resize(MAX_STEPS, NONE8);
                }
            }
        });
    }

    pub fn clear_pattern(&mut self, t: usize, p: usize) {
        self.edit(t, p, |pd| {
            pd.notes.clear();
            pd.auto = [Vec::new(), Vec::new()];
        });
    }

    pub fn copy_pattern(&mut self, t: usize, p: usize) {
        self.clip = Some(self.pd(t, p).clone());
        self.say(format!("Copied T{} P{}", t + 1, p + 1));
    }

    pub fn paste_pattern(&mut self, t: usize, p: usize) -> bool {
        let Some(c) = self.clip.clone() else { return false };
        self.edit(t, p, |pd| *pd = c);
        true
    }

    /// Queues pattern `p` on track `t` for the launch quantisation (at once when stopped).
    pub fn launch_pattern(&mut self, t: usize, p: usize) {
        use std::sync::atomic::Ordering::Relaxed;
        self.ed[t] = p as u8;
        if self.clock.running() && self.sh.playing.load(Relaxed) {
            self.sh.tr[t].req.store(p as i32, Relaxed);
        } else {
            self.p.tracks[t].cfg.cur = p as u8;
            self.push_cfg(t);
            self.sh.tr[t].queued.store(-1, Relaxed);
        }
        self.dirty = true;
    }

    // -------------------------------------------------------------- algos

    pub fn algo(&mut self, t: usize, p: usize, a: Algo) {
        let scale = self.p.scale;
        let root = self.p.root;
        let mut rng = self.rng;
        self.edit(t, p, |pd| {
            let len_ticks = pd.len_ticks() as u32;
            match a {
                Algo::Invert => {
                    if !pd.notes.is_empty() {
                        let mean = pd.notes.iter().map(|n| n.key as i32).sum::<i32>() / pd.notes.len() as i32;
                        for n in &mut pd.notes {
                            n.key = (2 * mean - n.key as i32).clamp(0, 127) as u8;
                        }
                    }
                }
                Algo::Reverse => {
                    for n in &mut pd.notes {
                        n.tick = (len_ticks.saturating_sub(n.tick + n.len)).min(len_ticks.saturating_sub(1));
                    }
                }
                Algo::Shuffle => {
                    let mut ticks: Vec<(u32, i8)> = pd.notes.iter().map(|n| (n.tick, n.utime)).collect();
                    for i in (1..ticks.len()).rev() {
                        let j = rng.below(i as u32 + 1) as usize;
                        ticks.swap(i, j);
                    }
                    for (n, (t, u)) in pd.notes.iter_mut().zip(ticks) {
                        n.tick = t;
                        n.utime = u;
                    }
                }
                Algo::Walk => {
                    let mut order: Vec<usize> = (0..pd.notes.len()).collect();
                    order.sort_by_key(|i| pd.notes[*i].tick);
                    let mut k = order.first().map_or(60, |i| pd.notes[*i].key as i32);
                    for i in order {
                        let step = rng.below(5) as i32 - 2;
                        k = degree_shift(k, root, scale, step).clamp(24, 108);
                        pd.notes[i].key = k as u8;
                    }
                }
                Algo::VelUp | Algo::VelDown => {
                    for n in &mut pd.notes {
                        let f = n.tick as f32 / len_ticks.max(1) as f32;
                        let f = if a == Algo::VelUp { f } else { 1.0 - f };
                        n.vel = (30.0 + 97.0 * f) as u8;
                    }
                }
                Algo::Humanise => {
                    for n in &mut pd.notes {
                        n.utime = (n.utime as i32 + rng.spread(8)).clamp(-48, 47) as i8;
                        n.vel = (n.vel as i32 + rng.spread(10)).clamp(1, 127) as u8;
                    }
                }
                Algo::Double => {
                    let old = pd.len as u32;
                    let new = (old * 2).min(MAX_STEPS as u32);
                    let add: Vec<Note> = pd
                        .notes
                        .iter()
                        .map(|n| Note { tick: n.tick + old * STEP as u32, ..*n })
                        .filter(|n| n.tick < new * STEP as u32)
                        .collect();
                    pd.len = new as u16;
                    for n in add {
                        if pd.notes.len() < CAP {
                            pd.notes.push(n);
                        }
                    }
                }
                Algo::Thin => {
                    let mut i = 0;
                    pd.notes.retain(|_| {
                        i += 1;
                        i % 2 == 1
                    });
                }
                Algo::OctUp => {
                    for n in &mut pd.notes {
                        n.key = (n.key as i32 + 12).min(127) as u8;
                    }
                }
                Algo::OctDown => {
                    for n in &mut pd.notes {
                        n.key = (n.key as i32 - 12).max(0) as u8;
                    }
                }
                Algo::Chance(c) => {
                    for n in &mut pd.notes {
                        n.chance = c.clamp(1, 100);
                    }
                }
                Algo::Euclid { k, n, rot, key } => {
                    pd.notes.retain(|x| x.key != key);
                    let n = n.max(1) as i64;
                    for s in 0..pd.len as i64 {
                        if euclid_hit(s % n, k as i64, n, rot as i64) && pd.notes.len() < CAP {
                            pd.notes.push(Note::new((s * STEP) as u32, (STEP / 2) as u32, key, 100));
                        }
                    }
                }
            }
        });
        self.rng = rng;
    }

    // ------------------------------------------------------------- tracks

    fn cfg_edit<F: FnOnce(&mut TrackCfg)>(&mut self, t: usize, f: F) {
        let u = Undo::Cfg(t, self.p.tracks[t].cfg);
        self.push_undo(u);
        f(&mut self.p.tracks[t].cfg);
        self.push_cfg(t);
    }

    pub fn set_kind(&mut self, t: usize, k: Kind) {
        self.cfg_edit(t, |c| c.kind = k);
        if k == Kind::Trsp {
            self.set_leader(Some(t));
        } else if self.p.leader as usize == t {
            self.set_leader(None);
        }
    }

    pub fn set_leader(&mut self, t: Option<usize>) {
        use std::sync::atomic::Ordering::Relaxed;
        self.p.leader = t.map_or(NONE8, |t| t as u8);
        self.sh.leader.store(t.map_or(-1, |t| t as i32), Relaxed);
        self.dirty = true;
    }

    pub fn set_mode(&mut self, t: usize, m: RunMode) {
        self.cfg_edit(t, |c| c.mode = m);
    }

    pub fn set_loop(&mut self, t: usize, ls: u16, le: u16) {
        self.cfg_edit(t, |c| {
            c.ls = ls;
            c.le = le;
        });
    }

    pub fn toggle_mute(&mut self, t: usize) {
        let m = !self.p.tracks[t].cfg.mute;
        self.p.tracks[t].cfg.mute = m;
        self.push_cfg(t);
        self.dirty = true;
    }

    pub fn set_transpose(&mut self, t: usize, semis: i32) {
        self.cfg_edit(t, |c| c.transpose = semis.clamp(-48, 48) as i8);
    }

    pub fn toggle_follow(&mut self, t: usize) {
        self.cfg_edit(t, |c| c.follow_trsp = !c.follow_trsp);
    }

    pub fn set_chord(&mut self, t: usize, ch: usize) {
        self.cfg_edit(t, |c| c.chord = (ch % CHORDS.len()) as u8);
    }

    pub fn set_mod_base(&mut self, t: usize, lane: usize, v: u8) {
        let v = v.min(127);
        self.p.tracks[t].cfg.mod_a = if lane == 0 { v } else { self.p.tracks[t].cfg.mod_a };
        self.p.tracks[t].cfg.mod_b = if lane == 1 { v } else { self.p.tracks[t].cfg.mod_b };
        self.push_cfg(t);
        self.dirty = true;
    }

    pub fn set_fx(&mut self, t: usize, s: usize, kind: u8) {
        let u = Undo::Fx(t, self.p.tracks[t].fx);
        self.push_undo(u);
        let kind = kind % FX_COUNT;
        self.p.tracks[t].fx[s] = Slot { kind, on: true, p: fx_defaults(kind) };
        self.push_fx(t);
    }

    pub fn set_fx_param(&mut self, t: usize, s: usize, i: usize, v: i32) {
        let u = Undo::Fx(t, self.p.tracks[t].fx);
        self.push_undo(u);
        self.p.tracks[t].fx[s].p[i.min(2)] = v.clamp(0, 127) as u8;
        self.push_fx(t);
    }

    pub fn set_fx_param_raw(&mut self, t: usize, s: usize, i: usize, v: i32) {
        self.p.tracks[t].fx[s].p[i.min(2)] = v.clamp(0, 127) as u8;
        self.push_fx(t);
        self.dirty = true;
    }

    pub fn toggle_fx(&mut self, t: usize, s: usize) {
        let u = Undo::Fx(t, self.p.tracks[t].fx);
        self.push_undo(u);
        let on = !self.p.tracks[t].fx[s].on;
        self.p.tracks[t].fx[s].on = on;
        self.push_fx(t);
    }

    pub fn move_fx(&mut self, t: usize, s: usize, dir: i32) {
        let to = s as i32 + dir;
        if (0..SLOTS as i32).contains(&to) {
            let u = Undo::Fx(t, self.p.tracks[t].fx);
            self.push_undo(u);
            self.p.tracks[t].fx.swap(s, to as usize);
            self.push_fx(t);
        }
    }

    // ------------------------------------------------- sections and the song

    pub fn set_section_entry(&mut self, s: usize, t: usize, pat: u8) {
        self.p.sections[s][t] = pat;
        self.sh.set_section(s, t, pat);
        self.dirty = true;
    }

    /// Stores what every track is playing now as section `s`.
    pub fn capture_section(&mut self, s: usize) {
        for t in 0..TRACKS {
            let pat = self.playing_pat(t) as u8;
            let used = !self.pd(t, pat as usize).is_empty();
            self.set_section_entry(s, t, if used { pat } else { NONE8 });
        }
        self.say(format!("Section {} captured", s + 1));
    }

    pub fn launch_section(&mut self, s: usize) {
        self.sh.section_req.store(s as i32, std::sync::atomic::Ordering::Relaxed);
    }

    fn push_song(&self) {
        self.sh.set_song(&self.p.song);
    }

    pub fn song_add(&mut self, section: u8, bars: u8) {
        if self.p.song.len() < SONG_MAX {
            self.p.song.push(SongStep { section, bars: bars.max(1) });
            self.push_song();
            self.dirty = true;
        }
    }

    pub fn song_del(&mut self, i: usize) {
        if i < self.p.song.len() {
            self.p.song.remove(i);
            self.push_song();
            self.dirty = true;
        }
    }

    pub fn song_edit(&mut self, i: usize, section_delta: i32, bars_delta: i32) {
        if let Some(s) = self.p.song.get_mut(i) {
            s.section = (s.section as i32 + section_delta).rem_euclid(SECTIONS as i32) as u8;
            s.bars = (s.bars as i32 + bars_delta).clamp(1, 64) as u8;
            self.push_song();
            self.dirty = true;
        }
    }

    pub fn song_clear(&mut self) {
        self.p.song.clear();
        self.push_song();
        self.dirty = true;
    }

    pub fn song_play(&mut self, on: bool) {
        self.sh.song_on.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    // ----------------------------------------------------------- snapshots

    pub fn save_snap(&mut self, i: usize) {
        let s = Snapshot {
            used: true,
            cur: (0..TRACKS).map(|t| self.playing_pat(t) as u8).collect(),
            mute: self.p.tracks.iter().map(|t| t.cfg.mute).collect(),
            transpose: self.p.tracks.iter().map(|t| t.cfg.transpose).collect(),
        };
        self.p.snaps[i.min(SNAPS - 1)] = s;
        self.dirty = true;
        self.say(format!("Snapshot {} stored", i + 1));
    }

    pub fn recall_snap(&mut self, i: usize) -> bool {
        let s = self.p.snaps[i.min(SNAPS - 1)].clone();
        if !s.used {
            return false;
        }
        for t in 0..TRACKS {
            self.p.tracks[t].cfg.mute = s.mute.get(t).copied().unwrap_or(false);
            self.p.tracks[t].cfg.transpose = s.transpose.get(t).copied().unwrap_or(0);
            self.push_cfg(t);
            if let Some(c) = s.cur.get(t) {
                if *c as usize != self.playing_pat(t) {
                    self.launch_pattern(t, *c as usize);
                }
            }
        }
        true
    }

    // ----------------------------------------------------------- modulation

    pub fn set_lfo(&mut self, i: usize, l: Lfo) {
        self.p.lfos[i] = l;
        self.sh.set_lfo(i, &l);
        self.dirty = true;
    }

    pub fn set_matrix(&mut self, i: usize, m: MatrixRow) {
        self.p.matrix[i] = m;
        self.sh.set_matrix(i, &m);
        self.dirty = true;
    }

    pub fn set_auto(&mut self, t: usize, p: usize, lane: usize, step: usize, v: u8) {
        let pd = &mut self.p.tracks[t].pats[p];
        if pd.auto[lane].is_empty() {
            pd.auto[lane] = vec![NONE8; MAX_STEPS];
        }
        if step < MAX_STEPS {
            pd.auto[lane][step] = v;
            self.sh.set_auto(t, p, lane, step, v);
            self.dirty = true;
        }
    }

    pub fn clear_auto(&mut self, t: usize, p: usize, lane: usize) {
        self.snapshot_pat(t, p);
        self.p.tracks[t].pats[p].auto[lane] = Vec::new();
        self.push_pat(t, p);
    }

    // ----------------------------------------------------------- transport

    pub fn set_bpm(&mut self, bpm: f32) {
        let b = bpm.clamp(30.0, 300.0);
        self.p.bpm = b;
        self.clock.set_bpm(b);
        self.dirty = true;
    }

    /// Averages the last few taps (four seconds apart at most) into a tempo.
    pub fn tap_tempo(&mut self) -> Option<f32> {
        let now = Instant::now();
        if self.taps.last().is_some_and(|l| now.duration_since(*l).as_secs_f32() > 2.0) {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 5 {
            self.taps.remove(0);
        }
        if self.taps.len() < 2 {
            return None;
        }
        let span = self.taps.last().unwrap().duration_since(self.taps[0]).as_secs_f32();
        let bpm = 60.0 * (self.taps.len() - 1) as f32 / span.max(0.01);
        self.set_bpm(bpm);
        Some(self.p.bpm)
    }

    pub fn set_scale(&mut self, root: u8, scale: u8) {
        use std::sync::atomic::Ordering::Relaxed;
        self.p.root = root % 12;
        self.p.scale = scale.min(SCALES.len() as u8 - 1);
        self.sh.root.store(self.p.root as i32, Relaxed);
        self.sh.scale.store(self.p.scale as i32, Relaxed);
        self.dirty = true;
    }

    pub fn set_launch_q(&mut self, q: u8) {
        self.p.launch_q = q.min(Q_END);
        self.sh.launch_q.store(self.p.launch_q as i32, std::sync::atomic::Ordering::Relaxed);
        self.dirty = true;
    }

    pub fn select_track(&mut self, t: usize) {
        self.sel = t.min(TRACKS - 1);
        self.sh.live_track.store(self.sel as i32, std::sync::atomic::Ordering::Relaxed);
    }

    // ----------------------------------------------------------- recording

    /// Arms (or disarms) recording on the selected track. Starting from a stop
    /// plays a count-in of `count_in` beats first.
    pub fn record(&mut self, on: bool, count_in: i32) {
        use std::sync::atomic::Ordering::Relaxed;
        if on {
            self.sh.rec_track.store(self.sel as i32, Relaxed);
            self.sh.live_track.store(self.sel as i32, Relaxed);
            self.rec_cleared = false;
            if !self.clock.running() {
                self.sh.count_in.store(count_in, Relaxed);
                self.clock.start();
            }
        } else {
            self.sh.rec_track.store(-1, Relaxed);
        }
    }

    pub fn recording(&self) -> bool {
        self.sh.rec_track.load(std::sync::atomic::Ordering::Relaxed) >= 0
    }

    /// Takes what the audio thread captured and writes it into the playing
    /// pattern of the recorded track (quantised if asked). Returns how many notes.
    pub fn pump_rec(&mut self) -> usize {
        let mut got = Vec::new();
        self.sh.pop_rec(&mut self.rec_tail, &mut got);
        let n = got.len();
        for (t, mut note) in got {
            let p = self.playing_pat(t);
            let g = REC_Q[(self.rec_quant as usize).min(REC_Q.len() - 1)].1;
            if g > 0 {
                let len_ticks = self.pd(t, p).len_ticks();
                note.tick = ((((note.tick as i64 + g / 2) / g) * g) % len_ticks) as u32;
                note.len = note.len.max(g as u32 / 2);
            }
            let mode = self.sh.rec_mode.load(std::sync::atomic::Ordering::Relaxed);
            if mode == 1 && !self.rec_cleared {
                self.p.tracks[t].pats[p].notes.clear();
                self.rec_cleared = true;
            }
            let (stored, replaced) = self.add_note_quiet(t, p, note);
            if mode == 2 {
                // A looper: every pass of the loop is a layer of its own.
                let loops = self.sh.tr[t].loops.load(std::sync::atomic::Ordering::Relaxed);
                let fresh = loops != self.layer_loops || self.layers.last().map_or(true, |l| l.track != t || l.pat != p);
                if fresh {
                    self.layer_loops = loops;
                    self.layers.push(Layer { track: t, pat: p, added: Vec::new() });
                    if self.layers.len() > 32 {
                        self.layers.remove(0);
                    }
                }
                if let Some(l) = self.layers.last_mut() {
                    l.added.push((stored, replaced));
                }
            }
        }
        n
    }

    fn add_note_quiet(&mut self, t: usize, p: usize, n: Note) -> (Note, Option<Note>) {
        let mut replaced = None;
        let pd = &mut self.p.tracks[t].pats[p];
        let max = pd.len_ticks() as u32;
        let mut n = n;
        n.tick = n.tick.min(max.saturating_sub(1));
        n.len = n.len.clamp(1, max.max(1));
        if let Some(i) = pd.notes.iter().position(|o| o.tick == n.tick && o.key == n.key) {
            replaced = Some(pd.notes[i]);
            pd.notes[i] = n;
        } else if pd.notes.len() < CAP {
            pd.notes.push(n);
        }
        self.dirty = true;
        self.push_pat(t, p);
        (n, replaced)
    }

    /// Takes the newest looper layer back off: its notes go, and the notes it had replaced return.
    pub fn undo_layer(&mut self) -> bool {
        let Some(l) = self.layers.pop() else { return false };
        let pd = &mut self.p.tracks[l.track].pats[l.pat];
        for (added, replaced) in l.added.iter().rev() {
            if let Some(i) = pd.notes.iter().position(|o| o.tick == added.tick && o.key == added.key) {
                match replaced {
                    Some(old) => pd.notes[i] = *old,
                    None => {
                        pd.notes.remove(i);
                    }
                }
            }
        }
        self.dirty = true;
        self.push_pat(l.track, l.pat);
        true
    }

    /// The name of what track `t` plays, from the patch map's route.
    pub fn plays_into(&self, t: usize) -> String {
        match (self.routes.get(t), &self.notes) {
            (Some(r), Some(n)) => n.route_name(r.load(std::sync::atomic::Ordering::Relaxed)),
            _ => "no note bus".into(),
        }
    }

    /// Steps the instrument track `t` plays (the same route the patch map's cable sets).
    pub fn step_plays_into(&mut self, t: usize, d: i32) {
        if let (Some(r), Some(n)) = (self.routes.get(t), &self.notes) {
            let next = n.step_route(r.load(std::sync::atomic::Ordering::Relaxed), d, "loom", false);
            r.store(next, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn load_project(&mut self, mut p: Project) {
        p.normalise();
        self.clock.set_bpm(p.bpm);
        self.sh.write_project(&p);
        self.p = p;
        self.undo.clear();
        self.redo.clear();
        self.ed = [0; TRACKS];
        for t in 0..TRACKS {
            self.ed[t] = self.p.tracks[t].cfg.cur;
        }
        self.sh.reset_req.store(true, std::sync::atomic::Ordering::Relaxed);
        self.dirty = false;
    }
}
