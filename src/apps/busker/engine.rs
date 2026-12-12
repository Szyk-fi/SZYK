//! The audio thread: one processor that is the whole show.
//!
//! input -> DC block -> feedback notches -> (listening: chords, dynamics, howls, tuner) -> effect chain ->
//! loops -> drums and Shadow's bass on the transport -> mix -> limiter -> out, and onto the audio bus as "Busker".
//!
//! The transport counts samples from the first bar line; a bar is a whole number of samples (`bar`), so loops,
//! drums and bass share one grid exactly. Commands from the interface (the stomp, the pads) are taken at the start
//! of each block, so a press lands within one block (about 10 ms at 512 frames) of when it was made.

use super::analysis::Analyzer;
use super::drums::{self, Drummer, GROOVES};
use super::fx::{Chain, BLOCK};
use super::looper::{bars_for, Track, MAX_S};
use super::safe::{Hunter, Limiter};
use super::settings::*;
use super::shadow::{self, Bassist, Follower};
use super::shared::*;
use crate::apps::amp_neural::testsig::TestGuitar;
use crate::apps::analog_drums::kits::Kit;
use crate::apps::pedalboard::defs::Ctx;
use crate::apps::voice_kit::{publish, SourceReader};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, BUS_FRAMES, NO_SOURCE};
use crate::util::AtomicF32;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The Source value of the built-in test guitar (any other value is an audio-bus source).
pub const TEST_INPUT: usize = usize::MAX - 1;
/// A double tap: the second stomp within this long of the first.
pub const DOUBLE_S: f32 = 0.45;

pub struct Wiring {
    pub sh: Arc<Shared>,
    pub bus: Option<Arc<AudioBus>>,
    pub bus_out: Option<Arc<Mutex<Vec<f32>>>>,
    pub mix: Option<(Arc<AtomicF32>, Arc<AtomicF32>)>,
    /// The apps loaded in the rack (backing music, drums, synths...), mixed in with the master below.
    pub rack: Option<crate::rack::RackMix>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Last {
    None,
    Rec(usize),
    Dub(usize),
    Part,
}

pub struct Engine {
    sh: Arc<Shared>,
    reader: Option<SourceReader>,
    bus_out: Option<Arc<Mutex<Vec<f32>>>>,
    mix: Option<(Arc<AtomicF32>, Arc<AtomicF32>)>,
    rack: Option<crate::rack::RackMix>,
    rackb: Vec<f32>,
    pairs: Arc<crate::out_pairs::OutPairs>,
    test: TestGuitar,
    chain: Chain,
    pub an: Analyzer,
    hunter: Hunter,
    lim: Limiter,
    fol: Follower,
    bass: Bassist,
    drummer: Drummer,
    pub tracks: Vec<Track>,
    running: bool,
    pub pos: u64,
    /// Samples in a bar.
    pub bar: u64,
    /// The take that sets the tempo, recorded before there is one (its track).
    free_rec: Option<usize>,
    free_n: u64,
    part: usize,
    pending: Option<(usize, u64)>,
    fill: Option<(u64, u64)>,
    crash_at: u64,
    end_at: u64,
    ended: bool,
    armed_override: Option<usize>,
    band_on: bool,
    band_join_at: u64,
    last_step: i64,
    played_chord: i32,
    hits: [(u64, u8, f32); 32],
    nhits: usize,
    last: Last,
    last_at: u64,
    clock: u64,
    inb: Vec<f32>,
    out: Vec<f32>,
    dc_x: f32,
    dc_y: f32,
    panic_seen: u32,
    in_peak: f32,
    out_peak: f32,
    cpu: f32,
    sr: f32,
}

impl Engine {
    /// Built on the interface thread: every buffer is taken here.
    pub fn new(w: Wiring) -> Engine {
        let cap = (48_000.0 * MAX_S) as usize;
        Engine {
            reader: w.bus.map(SourceReader::new),
            bus_out: w.bus_out,
            mix: w.mix,
            rack: w.rack,
            rackb: vec![0.0; BUS_FRAMES],
            pairs: crate::out_pairs::OutPairs::shared(),
            test: TestGuitar::new(),
            chain: Chain::new(),
            an: Analyzer::new(),
            hunter: Hunter::new(),
            lim: Limiter::new(),
            fol: Follower::new(),
            bass: Bassist::new(),
            drummer: Drummer::new(),
            tracks: (0..TRACKS).map(|_| Track::new(cap)).collect(),
            running: false,
            pos: 0,
            bar: 0,
            free_rec: None,
            free_n: 0,
            part: 0,
            pending: None,
            fill: None,
            crash_at: u64::MAX,
            end_at: u64::MAX,
            ended: false,
            armed_override: None,
            band_on: false,
            band_join_at: u64::MAX,
            last_step: -1,
            played_chord: -1,
            hits: [(0, 0, 0.0); 32],
            nhits: 0,
            last: Last::None,
            last_at: 0,
            clock: 0,
            inb: vec![0.0; BUS_FRAMES],
            out: vec![0.0; BUS_FRAMES],
            dc_x: 0.0,
            dc_y: 0.0,
            panic_seen: w.sh.panic.load(Relaxed),
            in_peak: 0.0,
            out_peak: 0.0,
            cpu: 0.0,
            sr: 48_000.0,
            sh: w.sh,
        }
    }

    // ------------------------------------------------------------------------------------------ the transport

    fn locked(&self) -> bool {
        self.tracks.iter().any(|t| t.len > 0 || matches!(t.state, T_REC | T_ARMED))
    }

    fn any_loop(&self) -> bool {
        self.tracks.iter().any(|t| t.has_loop())
    }

    fn tempo_bar(&self) -> u64 {
        let bpm = self.sh.get(C_TEMPO).clamp(30.0, 300.0);
        (self.sr as f64 * 240.0 / bpm as f64).round() as u64
    }

    fn next_bar(&self, from: u64) -> u64 {
        let b = self.bar.max(1);
        from.div_ceil(b) * b
    }

    fn start(&mut self) {
        self.running = true;
        self.pos = 0;
        self.last_step = -1;
        self.nhits = 0;
        self.ended = false;
    }

    fn stop(&mut self) {
        self.running = false;
        self.pending = None;
        self.fill = None;
        self.end_at = u64::MAX;
        self.band_on = false;
        self.band_join_at = u64::MAX;
        self.bass.release();
        self.nhits = 0;
        for t in self.tracks.iter_mut() {
            match t.state {
                T_ARMED | T_REC => t.clear(),
                T_DUB => t.state = T_PLAY,
                _ => {}
            }
        }
        if let Some(t) = self.free_rec.take() {
            self.tracks[t].clear();
        }
    }

    /// The track the next take goes to: the one picked by hand, else the part's own.
    fn armed(&self) -> Option<usize> {
        if let Some(t) = self.armed_override {
            return Some(t);
        }
        match self.sh.part_rec[self.part].load(Relaxed) {
            0 => None,
            t => Some((t as usize - 1).min(TRACKS - 1)),
        }
    }

    fn mask(&self, part: usize) -> u8 {
        let rec = self.sh.part_rec[part].load(Relaxed);
        self.sh.part_mask[part].load(Relaxed) | if rec > 0 { 1 << (rec - 1) } else { 0 }
    }

    // ------------------------------------------------------------------------------------------ the stomp

    fn stomp(&mut self) {
        if self.ended {
            return;
        }
        // stopped with loops waiting: the stomp starts them again first
        if !self.running && self.free_rec.is_none() && self.any_loop() {
            self.start();
            self.sh.say(8);
            return;
        }
        let Some(t) = self.armed() else {
            self.end_song();
            return;
        };
        match self.tracks[t].state {
            T_EMPTY => self.start_rec(t),
            T_ARMED => {
                self.tracks[t].clear();
                self.sh.say(10);
            }
            T_REC => self.close_rec(t),
            T_PLAY => {
                self.tracks[t].start_dub();
                self.last = Last::Dub(t);
                self.last_at = self.clock;
                self.sh.say(4);
            }
            _ => {
                self.tracks[t].state = T_PLAY;
                self.armed_override = None;
                let next = self.part + 1;
                if next >= NPART {
                    self.end_song();
                } else {
                    self.request_part(next);
                    self.last = Last::Part;
                    self.last_at = self.clock;
                }
            }
        }
    }

    fn start_rec(&mut self, t: usize) {
        self.last = Last::Rec(t);
        self.last_at = self.clock;
        if !self.running {
            if self.any_loop() {
                self.start();
            } else {
                // the first loop: free, it will set the tempo
                self.free_rec = Some(t);
                self.free_n = 0;
                self.tracks[t].arm(0);
                self.sh.say(2);
                return;
            }
        }
        let quant = self.sh.geti(C_QUANT) == 1;
        let at = if quant { self.next_bar(self.pos) } else { self.pos };
        self.tracks[t].arm(at);
        self.sh.say(if at > self.pos { 1 } else { 2 });
    }

    fn close_rec(&mut self, t: usize) {
        if self.free_rec == Some(t) {
            self.free_rec = None;
            let n = self.tracks[t].rec_n;
            if (n as f32) < 0.25 * self.sr {
                self.tracks[t].clear();
                self.sh.say(9);
                return;
            }
            let bars = bars_for(n, self.sr) as u64;
            self.bar = (n as u64 / bars).max(1);
            let len = (self.bar * bars) as usize;
            self.tracks[t].close(0, len);
            self.sh.set(C_TEMPO, (self.sr as f64 * 240.0 / self.bar as f64) as f32);
            self.start();
            self.sh.say(3);
            return;
        }
        let tr = &mut self.tracks[t];
        if tr.state != T_REC {
            tr.clear();
            return;
        }
        let start = tr.start_at;
        let elapsed = self.pos.saturating_sub(start);
        let quant = self.sh.geti(C_QUANT) == 1;
        let b = self.bar.max(1);
        if !quant {
            tr.close(start, elapsed as usize);
        } else {
            let into = elapsed % b;
            if elapsed >= b && into < b * 12 / 100 {
                // a late press just past the bar line: the take ends on that line
                tr.close(start, (elapsed - into) as usize);
            } else {
                tr.end_at = start + elapsed.div_ceil(b).max(1) * b;
                self.sh.say(2);
                return;
            }
        }
        self.sh.say(3);
    }

    fn request_part(&mut self, k: usize) {
        let k = k.min(NPART - 1);
        if !self.running {
            self.apply_part(k);
            return;
        }
        let b = self.bar.max(1);
        let mut at = self.next_bar(self.pos + 1);
        if at - self.pos < b / 4 {
            at += b;
        }
        self.pending = Some((k, at));
        if self.sh.geti(C_FILLS) == 1 {
            let len = (at - self.pos).min(b / 2);
            self.fill = Some((at - len, at));
        }
        self.sh.say(5);
    }

    fn apply_part(&mut self, k: usize) {
        self.part = k;
        self.pending = None;
        for m in self.sh.st.muted.iter() {
            m.store(false, Relaxed);
        }
        self.crash_at = self.pos;
    }

    fn end_song(&mut self) {
        if !self.running {
            self.ended = true;
            self.sh.say(6);
            return;
        }
        let b = self.bar.max(1);
        let mut at = self.next_bar(self.pos + 1);
        if at - self.pos < b / 4 {
            at += b;
        }
        self.end_at = at;
        if self.sh.geti(C_FILLS) == 1 {
            self.fill = Some((at - (at - self.pos).min(b / 2), at));
        }
        self.sh.say(6);
    }

    fn command(&mut self, c: Cmd) {
        match c {
            Cmd::Stomp => self.stomp(),
            Cmd::StopStart { revert } => {
                if revert && self.clock.saturating_sub(self.last_at) < (DOUBLE_S * 1.5 * self.sr) as u64 {
                    match self.last {
                        Last::Rec(t) | Last::Dub(t) => {
                            if self.free_rec == Some(t) {
                                self.free_rec = None;
                            }
                            self.tracks[t].undo();
                        }
                        Last::Part => {
                            self.pending = None;
                            self.fill = None;
                        }
                        Last::None => {}
                    }
                    self.last = Last::None;
                }
                if self.running || self.free_rec.is_some() {
                    self.stop();
                    self.sh.say(7);
                } else {
                    self.ended = false;
                    self.start();
                    self.sh.say(8);
                }
            }
            Cmd::Part(k) => {
                self.ended = false;
                self.armed_override = None;
                self.request_part(k as usize);
            }
            Cmd::Undo(t) => {
                let t = if (t as usize) < TRACKS { Some(t as usize) } else { self.last_track() };
                let ok = t.map(|t| {
                    if self.free_rec == Some(t) {
                        self.free_rec = None;
                    }
                    self.tracks[t].undo()
                });
                self.sh.say(if ok == Some(true) { 10 } else { 9 });
            }
            Cmd::Clear(t) => {
                if let Some(tr) = self.tracks.get_mut(t as usize) {
                    tr.clear();
                    if self.free_rec == Some(t as usize) {
                        self.free_rec = None;
                    }
                }
            }
            Cmd::Half(t) => {
                let min = self.bar.max(1) as usize;
                if let Some(tr) = self.tracks.get_mut(t as usize) {
                    tr.half(min);
                }
            }
            Cmd::Double(t) => {
                if let Some(tr) = self.tracks.get_mut(t as usize) {
                    if !tr.double() && tr.has_loop() {
                        self.sh.say(11);
                    }
                }
            }
            Cmd::Mute(t) => {
                if let Some(m) = self.sh.st.muted.get(t as usize) {
                    m.store(!m.load(Relaxed), Relaxed);
                }
            }
            Cmd::Arm(t) => self.armed_override = if (t as usize) < TRACKS { Some(t as usize) } else { None },
            Cmd::Fill => {
                if self.running {
                    let b = self.bar.max(1);
                    let at = self.next_bar(self.pos + 1);
                    self.fill = Some((at - (at - self.pos).min(b / 2), at));
                }
            }
            Cmd::ClearNotches => self.hunter.clear(),
            Cmd::NewSong => {
                self.stop();
                for t in self.tracks.iter_mut() {
                    t.clear();
                }
                self.part = 0;
                self.ended = false;
                self.armed_override = None;
                self.an.forget();
                self.played_chord = -1;
                self.last = Last::None;
            }
        }
    }

    /// The track the last stomp worked on, else the armed one.
    fn last_track(&self) -> Option<usize> {
        match self.last {
            Last::Rec(t) | Last::Dub(t) => Some(t),
            _ => self.armed(),
        }
    }

    // ------------------------------------------------------------------------------------------ drums and bass

    fn shadow_mode(&self) -> usize {
        self.sh.geti(C_SHADOW).min(3)
    }

    /// The drums' strength now: 0 off, 1 soft, 2 mid, 3 full, and a velocity scale.
    fn drum_level(&self) -> (usize, f32) {
        let part = self.sh.part_drums[self.part].load(Relaxed).min(3) as usize;
        if part == 0 {
            return (0, 0.0);
        }
        let mode = self.shadow_mode();
        if mode == 1 || mode == 3 {
            if !self.band_on {
                return (0, 0.0);
            }
            let follow = self.sh.get(C_FOLLOW) / 100.0;
            let i = self.fol.intensity;
            let dynl = 1.0 + (i * 2.0).round();
            let lvl = (part as f32 + (dynl - part as f32) * follow).round().clamp(1.0, 3.0) as usize;
            (lvl, 1.0 - follow * 0.45 * (1.0 - i))
        } else {
            (part, 1.0)
        }
    }

    fn schedule(&mut self, at: u64, v: usize, vel: f32) {
        if self.nhits < self.hits.len() {
            self.hits[self.nhits] = (at, v as u8, vel);
            self.nhits += 1;
        }
    }

    fn on_step(&mut self, s: i64) {
        let step = (s.rem_euclid(16)) as usize;
        let b = self.bar.max(1) as f64;
        let step_len = b / 16.0;
        let at = (s as f64 * step_len).round() as u64;
        let (lvl, vscale) = self.drum_level();
        let style = self.sh.geti(C_STYLE).min(GROOVES.len() - 1);
        let g = &GROOVES[style];
        if lvl > 0 {
            let swing = (self.sh.get(C_SWING) / 60.0) as f64;
            let mut delay = 0.0f64;
            if step % 2 == 1 {
                delay += swing * step_len / 3.0;
            }
            if step % 4 == 2 {
                delay += (g.eighth_swing - 0.5) as f64 * 4.0 * step_len * 0.5;
            }
            let delay = delay as u64;
            let in_fill = self.fill.is_some_and(|(f0, f1)| at >= f0 && at < f1);
            if in_fill {
                let from = self.fill.map_or(step, |(f0, _)| ((f0 as f64 / step_len).round() as i64).rem_euclid(16) as usize);
                let mut out = [(0usize, 0.0f32); 3];
                let n = drums::fill_hits(step, from, &mut out);
                for (v, vel) in out.iter().take(n) {
                    self.schedule(at, *v, vel * vscale);
                }
            } else {
                for (v, pat) in g.levels[lvl - 1].iter() {
                    let vel = drums::vel_of(pat.as_bytes()[step]);
                    if vel > 0.0 {
                        let d = if *v == drums::BD && step % 4 == 0 { 0 } else { delay };
                        self.schedule(at + d, *v, vel * vscale);
                    }
                }
            }
            if step == 0 && self.crash_at <= at && at.saturating_sub(self.crash_at) < step_len as u64 + 1 {
                self.schedule(at, drums::CY, 0.85 * vscale);
            }
        }
        // the bass, on eighths
        let mode = self.shadow_mode();
        if mode >= 2 && self.band_on && step % 2 == 0 && self.sh.part_drums[self.part].load(Relaxed) > 0 {
            let chord = if self.an.chord >= 0 { self.an.chord } else { self.played_chord };
            let bstyle = self.sh.geti(C_BSTYLE);
            let e = step / 2;
            let inten = self.fol.intensity;
            let mut note = shadow::figure(bstyle, chord, e, inten);
            // a new chord is taken on the next eighth, not left until the figure's next note
            if note.is_none() && chord >= 0 && chord != self.played_chord {
                note = Some(shadow::bass_root(chord / 4));
            }
            if let Some(n) = note {
                let mut gap = 1;
                while gap < 8 && shadow::figure(bstyle, chord, (e + gap) % 8, inten).is_none() {
                    gap += 1;
                }
                let len = (gap as f64 * step_len * 2.0 * 0.85) as u64;
                let p = shadow::bass_patch(self.sh.get(C_BTONE) / 100.0);
                self.bass.play(n, e == 0 && inten > 0.5, len, &p);
                self.played_chord = chord;
            }
        }
    }

    // ------------------------------------------------------------------------------------------ one block

    fn read_input(&mut self, frames: usize) {
        let src = self.sh.source.load(Relaxed);
        let gain = 10f32.powf(self.sh.get(C_GAIN) / 20.0);
        if src == TEST_INPUT {
            for i in 0..frames {
                self.inb[i] = self.test.next(self.sr) * 0.4;
            }
        } else if src == NO_SOURCE || self.reader.is_none() {
            self.inb[..frames].fill(0.0);
        } else if let Some(r) = self.reader.as_mut() {
            let b = r.read(src);
            let n = b.len().min(frames);
            self.inb[..n].copy_from_slice(&b[..n]);
            self.inb[n..frames].fill(0.0);
        }
        for i in 0..frames {
            let x = self.inb[i] * gain;
            // DC blocker (a pole at 0.995: -3 dB near 38 Hz at 48 kHz, below a guitar's low E)
            let y = x - self.dc_x + 0.995 * self.dc_y;
            self.dc_x = x;
            self.dc_y = if y.abs() < 1e-20 { 0.0 } else { y };
            self.inb[i] = self.dc_y;
        }
    }

    pub fn render(&mut self, frames: usize, sr: f32) {
        self.sr = sr;
        let sh = Arc::clone(&self.sh);
        let p = sh.panic.load(Relaxed);
        if p != self.panic_seen {
            self.panic_seen = p;
            self.drummer.silence();
            self.bass.release();
            self.chain.reset();
            self.stop();
        }
        while let Some(c) = sh.cmds.pop() {
            self.command(c);
        }
        self.chain.collect(&sh);
        if !self.locked() {
            let nb = self.tempo_bar();
            if self.bar > 0 && nb != self.bar && self.running {
                self.pos = (self.pos as f64 * nb as f64 / self.bar as f64) as u64;
                self.last_step = -1;
            }
            self.bar = nb;
        }
        self.drummer.kit = Kit::from_index(sh.geti(C_KIT));
        self.read_input(frames);
        let safe = sh.geti(C_SAFE) == 1;
        let sense = sh.get(C_HOWL) / 100.0;
        self.hunter.set_depth(sh.get(C_NDEPTH), sr);
        let thr = shadow::threshold(sh.get(C_SENS));
        let tmute = sh.geti(C_TMUTE) == 1;
        let live = sh.get(C_LIVE) / 100.0;
        let lloops = sh.get(C_LOOPS) / 100.0;
        let ldrums = sh.get(C_DRUMS) / 100.0;
        let lbass = sh.get(C_BASS) / 100.0;
        let master = sh.get(C_MASTER) / 100.0;
        let ceil = 10f32.powf(sh.get(C_CEIL) / 20.0);
        let mode = self.shadow_mode();
        let bpatch = shadow::bass_patch(sh.get(C_BTONE) / 100.0);
        for t in 0..TRACKS {
            self.tracks[t].level = sh.st.track_level[t].get().clamp(0.0, 1.0);
        }
        let mut tw = sh.tuner_w.load(Relaxed);
        self.lim.min_gain = 1.0;
        if let Some(r) = self.rack.as_mut() {
            r.render(&mut self.rackb[..frames]);
            // Slots sent to Out 2 or Out 3 go to those device outputs as well as, or instead of, the main mix.
            for p in 0..crate::out_pairs::PAIRS {
                if r.pair_used(p) {
                    self.pairs.write(p, r.pair(p));
                }
            }
        }
        let mut pos0 = 0;
        while pos0 < frames {
            let n = (frames - pos0).min(BLOCK);
            let mut g = [0.0f32; BLOCK];
            for i in 0..n {
                let mut x = self.inb[pos0 + i];
                if safe {
                    x = self.hunter.run(x);
                }
                self.in_peak = self.in_peak.max(x.abs());
                sh.tuner[tw % TUNER_RING].set(x);
                tw = tw.wrapping_add(1);
                if self.an.push(x, sr) && safe {
                    let bin = self.an.bin_hz(1.0);
                    self.hunter.look(&self.an.mag, bin, sense, sr);
                }
                let onset = self.fol.tick(x, thr, sr);
                if onset && mode > 0 && self.free_rec.is_none() && !self.ended {
                    self.band_wakes(pos0 + i);
                }
                g[i] = if tmute { 0.0 } else { x };
            }
            let beat = if self.bar > 0 { ((self.pos as f64 * 4.0 / self.bar as f64) % 1.0) as f32 } else { 0.0 };
            let ctx = Ctx { sr, bpm: (sr as f64 * 240.0 / self.bar.max(1) as f64) as f32, tapped: true, aux: false, beat, n, mode: 0 };
            self.chain.run(&mut g[..n], &sh, &ctx);
            for i in 0..n {
                let gtr = g[i];
                let (loops, _) = self.tick_transport(gtr, sr);
                let d = self.drummer.tick(sr);
                let b = self.bass.tick(&bpatch, sr);
                let m = (gtr * live + loops * lloops + d * ldrums * 0.8 + b * lbass * 0.9 + self.rackb[pos0 + i]) * master;
                let y = if safe { self.lim.run(m, ceil, sr) } else { 0.98 * (m / 0.98).tanh() };
                self.out[pos0 + i] = if y.is_finite() { y } else { 0.0 };
                self.out_peak = self.out_peak.max(y.abs());
            }
            pos0 += n;
        }
        sh.tuner_w.store(tw, Relaxed);
        self.fol.sink(frames, sr);
        // the band stops when you stop
        if mode > 0 && self.band_on {
            let beat_len = self.bar.max(1) / 4;
            let stop_after = sh.get(C_STOPB).max(1.0) as u64 * beat_len;
            if self.fol.quiet_for > stop_after {
                self.band_on = false;
                self.bass.release();
                if !self.any_loop() && self.running {
                    self.running = false;
                    self.pending = None;
                    self.fill = None;
                }
            }
        }
        if mode == 0 {
            self.band_on = false;
        }
        if let Some(o) = &self.bus_out {
            publish(o, &self.out[..frames]);
        }
        self.report(frames);
    }

    /// An onset while the band is not playing: it comes in. With loops running it joins at the next bar line;
    /// with nothing running the strum is beat one.
    fn band_wakes(&mut self, _offset: usize) {
        if self.band_on || self.band_join_at != u64::MAX {
            return;
        }
        if self.running {
            self.band_join_at = self.next_bar(self.pos + 1);
        } else {
            self.start();
            self.band_on = true;
        }
    }

    /// One sample of the transport: steps, part changes, the song's end, the loops. Returns the loops' sum.
    #[inline]
    fn tick_transport(&mut self, gtr: f32, sr: f32) -> (f32, i64) {
        if let Some(t) = self.free_rec {
            self.tracks[t].tick(self.free_n, gtr, false, sr);
            self.free_n += 1;
            if self.tracks[t].full() {
                self.close_rec(t);
                self.sh.say(11);
            }
        }
        if !self.running {
            let mut s = 0.0;
            for (k, tr) in self.tracks.iter_mut().enumerate() {
                if Some(k) != self.free_rec {
                    s += tr.tick(self.pos, 0.0, false, sr);
                }
            }
            return (s, -1);
        }
        let pos = self.pos;
        if pos >= self.band_join_at {
            self.band_join_at = u64::MAX;
            self.band_on = true;
        }
        if let Some((k, at)) = self.pending {
            if pos >= at {
                self.apply_part(k);
                self.fill = None;
            }
        }
        if pos >= self.end_at {
            self.schedule(pos, drums::CY, 0.9);
            self.schedule(pos, drums::BD, 0.9);
            self.stop();
            self.ended = true;
            self.end_at = u64::MAX;
        }
        if let Some((_, f1)) = self.fill {
            if pos >= f1 {
                self.fill = None;
            }
        }
        let s = (pos as f64 * 16.0 / self.bar.max(1) as f64) as i64;
        if s != self.last_step && self.running {
            self.last_step = s;
            self.on_step(s);
        }
        // due drum hits
        let mut k = 0;
        while k < self.nhits {
            if self.hits[k].0 <= pos {
                let (_, v, vel) = self.hits[k];
                self.drummer.hit(v as usize, vel, sr);
                self.sh.st.drum_hits.fetch_add(1, Relaxed);
                self.nhits -= 1;
                self.hits[k] = self.hits[self.nhits];
            } else {
                k += 1;
            }
        }
        let mask = self.mask(self.part);
        let mut sum = 0.0;
        let running = self.running;
        for (t, tr) in self.tracks.iter_mut().enumerate() {
            if Some(t) == self.free_rec {
                continue;
            }
            let heard = running && mask & (1 << t) != 0 && !self.sh.st.muted[t].load(Relaxed);
            sum += tr.tick(pos, gtr, heard, sr);
            if tr.state == T_REC {
                if tr.end_at != u64::MAX && pos + 1 >= tr.end_at {
                    let (o, l) = (tr.start_at, (tr.end_at - tr.start_at) as usize);
                    tr.close(o, l);
                } else if tr.full() {
                    let b = self.bar.max(1) as usize;
                    let l = if tr.rec_n >= b { tr.rec_n / b * b } else { tr.rec_n };
                    let o = tr.start_at;
                    tr.close(o, l);
                }
            }
        }
        if self.running {
            self.pos += 1;
        }
        (sum, s)
    }

    fn report(&mut self, frames: usize) {
        let st = &self.sh.st;
        for (t, tr) in self.tracks.iter().enumerate() {
            st.track_state[t].store(tr.state, Relaxed);
            let len = if tr.state == T_REC { tr.rec_n } else { tr.len };
            st.track_len[t].store(len as u32, Relaxed);
            let p = if tr.has_loop() { tr.index(self.pos) as f32 / tr.len.max(1) as f32 } else { 0.0 };
            st.track_pos[t].set(p);
            st.track_layer[t].store(tr.has_layer, Relaxed);
            st.track_heard[t].store(tr.gain > 0.05, Relaxed);
        }
        st.armed.store(self.armed().map_or(255, |t| t as u8), Relaxed);
        st.part.store(self.part as u8, Relaxed);
        st.pending.store(self.pending.map_or(255, |(k, _)| k as u8), Relaxed);
        st.running.store(self.running || self.free_rec.is_some(), Relaxed);
        st.bar.store(if self.locked() || self.running { self.bar as u32 } else { 0 }, Relaxed);
        st.phase.set(if self.bar > 0 { (self.pos % self.bar) as f32 / self.bar as f32 } else { 0.0 });
        st.bars.store(self.pos / self.bar.max(1), Relaxed);
        st.locked.store(self.locked(), Relaxed);
        st.ended.store(self.ended, Relaxed);
        st.band_on.store(self.band_on, Relaxed);
        st.playing.store(self.fol.playing(), Relaxed);
        st.chord.store(self.an.chord, Relaxed);
        st.candidate.store(self.an.candidate, Relaxed);
        st.chord_score.set(self.an.score);
        for i in 0..12 {
            st.chroma[i].set(self.an.chroma[i]);
        }
        st.intensity.set(self.fol.intensity);
        st.onsets.store(self.fol.onsets, Relaxed);
        st.bass_note.store(self.bass.note, Relaxed);
        st.in_level.set(self.in_peak.min(1.5).max(st.in_level.get() * 0.85));
        st.out_level.set(self.out_peak.min(1.5).max(st.out_level.get() * 0.85));
        st.limiter_gr.set(self.lim.min_gain);
        self.in_peak = 0.0;
        self.out_peak = 0.0;
        for i in 0..NNOTCH {
            st.notch_hz[i].set(if self.hunter.active[i] { self.hunter.notches[i].hz } else { 0.0 });
        }
        st.howl_hz.set(self.hunter.watching);
        st.level_now.store(self.drum_level().0 as u8, Relaxed);
        self.clock += frames as u64;
    }
}

pub struct Proc {
    pub e: Engine,
}

impl AudioProcessor for Proc {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        let channels = channels.max(1);
        let frames = (buffer.len() / channels).min(BUS_FRAMES);
        buffer.fill(0.0);
        if frames == 0 || !sr.is_finite() || !(8000.0..=192_000.0).contains(&sr) {
            return;
        }
        let t0 = Instant::now();
        self.e.sh.rate.set(sr);
        self.e.sh.st.out_channels.store(channels as u32, Relaxed);
        self.e.render(frames, sr);
        let fader = self.e.mix.as_ref().map_or(1.0, |(a, b)| (a.get() + b.get()).clamp(0.0, 2.0));
        for (i, f) in buffer.chunks_mut(channels).take(frames).enumerate() {
            let y = (self.e.out[i] * fader).clamp(-0.99, 0.99);
            for s in f.iter_mut() {
                *s = y;
            }
        }
        let busy = t0.elapsed().as_secs_f32() / (frames as f32 / sr);
        self.e.cpu += (busy - self.e.cpu) * 0.1;
        self.e.sh.st.cpu.set(self.e.cpu);
    }
}
