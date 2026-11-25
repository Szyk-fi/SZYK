//! The UI-thread half of the Studio: owns the project, turns every edit into
//! commands for the engine, and turns the engine's events (finished takes,
//! clip starts and stops) back into project changes. No drawing and no input
//! mapping in here, so all of it is tested headless against the real engine.

use super::chain::ModUi;
use super::engine::*;
use super::insert::Insert;
use super::modsrc::ModDst;
use super::model::*;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NONE};
use super::device::{DevDrive, DevReg};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The note source the pads and a MIDI keyboard play through while a MIDI track is armed.
pub const LIVE: &str = "Studio Live";
/// Longest free-length recording, in bars.
pub const FREE_BARS: u32 = 16;

pub fn track_source(i: usize) -> String {
    format!("Studio T{}", i + 1)
}

pub fn mod_source(i: usize) -> String {
    format!("Studio: Auto {}", i + 1)
}

/// A control move being recorded into a lane: the raw (beat, value) samples of one pass over a clip, smoothed
/// and thinned into breakpoints when the pass ends.
pub struct AutoCap {
    pub t: usize,
    pub s: usize,
    pub id: LaneId,
    pub samples: Vec<(f64, f32)>,
    pub len: f64,
}

pub struct Studio {
    pub link: Arc<Link>,
    pub clock: Arc<Clock>,
    pub notes: Arc<NoteBus>,
    pub bus: Arc<AudioBus>,
    pub p: Project,
    pub hist: History,
    /// The cursor: (track, scene).
    pub sel: (usize, usize),
    pub status: String,
    pub arr_rec: bool,
    arr_open: [Option<(usize, f64, f64)>; TRACKS],
    /// Tracks the arrangement is driving (a launch takes a track back to the session).
    pub arr_on: [bool; TRACKS],
    /// Automation recording is armed: a moving control is captured into the playing clip (see `AutoCap`).
    pub auto_rec: bool,
    /// The lane the editor shows and the AUTO stepper picks.
    pub auto_id: LaneId,
    pub caps: Vec<AutoCap>,
    /// Instrument-dial lanes of the clip builds the engine holds, by `ClipRt::serial`.
    pub dev_reg: RefCell<HashMap<u64, DevReg>>,
    pub dev: DevDrive,
    pub frame_no: u64,
    dev_sig: Vec<(String, Option<usize>)>,
    next_route_check: Instant,
    pub dirty: bool,
    pub live: NoteOut,
    live_route: Arc<AtomicUsize>,
    live_keys: [u8; 128],
    routes: Vec<Arc<AtomicUsize>>,
    taps: Vec<Instant>,
    /// Where this project is saved, once it has been.
    pub dir: Option<PathBuf>,
    /// Where autosave goes; None = no autosave (tests).
    pub autosave: Option<PathBuf>,
    last_autosave: Instant,
    pub export: Option<std::thread::JoinHandle<Result<String, String>>>,
    pub(super) modbus: Option<(Arc<ModBus>, [Option<usize>; 4])>,
    /// Modulator routes, LEARN and the ModBus ends of both (see `chain.rs`).
    pub(super) mu: ModUi,
    pub link_armed: Option<Arc<crate::studio_link::StudioLink>>,
    next_input_wake: Instant,
}

impl Studio {
    /// Builds the controller and the per-track note outputs for the engine.
    pub fn new(link: Arc<Link>, clock: Arc<Clock>, notes: Arc<NoteBus>, bus: Arc<AudioBus>, modbus: Option<Arc<ModBus>>) -> (Studio, Vec<NoteOut>) {
        let outs: Vec<NoteOut> = (0..TRACKS).map(|i| notes.register_source_routed(&track_source(i), NONE)).collect();
        let live = notes.register_source_routed(LIVE, NONE);
        let sources = notes.sources();
        let route_of = |name: &str| sources.iter().find(|(n, _, _)| n == name).map(|(_, _, r)| Arc::clone(r)).unwrap_or_else(|| Arc::new(AtomicUsize::new(NONE)));
        let routes = (0..TRACKS).map(|i| route_of(&track_source(i))).collect();
        let live_route = route_of(LIVE);
        let mods = modbus.map(|m| {
            let idx = std::array::from_fn(|i| m.declare_source("studio", &mod_source(i)));
            (m, idx)
        });
        let mut p = Project::default();
        p.bpm = clock.bpm() as f64;
        p.beats_per_bar = clock.beats_per_bar.load(Ordering::Relaxed).max(1);
        let mut s = Studio {
            link,
            clock,
            notes,
            bus,
            p,
            hist: History::new(),
            sel: (0, 0),
            status: "Tap a clip to launch it".into(),
            arr_rec: false,
            arr_open: [None; TRACKS],
            arr_on: [false; TRACKS],
            auto_rec: false,
            auto_id: LaneId::builtin(AutoParam::Vol),
            caps: Vec::new(),
            dev_reg: RefCell::new(HashMap::new()),
            dev: DevDrive::default(),
            frame_no: 0,
            dev_sig: Vec::new(),
            next_route_check: Instant::now(),
            dirty: false,
            live,
            live_route,
            live_keys: [0; 128],
            routes,
            taps: Vec::new(),
            dir: None,
            autosave: None,
            last_autosave: Instant::now(),
            export: None,
            modbus: mods,
            mu: ModUi::default(),
            link_armed: None,
            next_input_wake: Instant::now(),
        };
        s.mod_declare();
        s.sync_all();
        (s, outs)
    }

    // ------------------------------------------------------------------ sync

    pub(super) fn push(&self, c: Cmd) {
        self.link.send(c);
    }

    pub fn globals(&self) -> Globals {
        let p = &self.p;
        Globals { bar: p.bar(), metronome: p.metronome, count_in: p.count_in, master: p.master, rev_size: p.reverb_size, rev_level: p.reverb_level, del_beats: p.delay_beats, del_fb: p.delay_fb, del_level: p.delay_level, loop_on: p.loop_on, loop_a: p.loop_a, loop_b: p.loop_b, swing: p.swing_beats() }
    }

    pub fn sync_globals(&self) {
        self.push(Cmd::Globals(self.globals()));
    }

    pub fn track_rt(&self, t: usize) -> TrackRt {
        let tr = &self.p.tracks[t];
        TrackRt { midi: tr.kind == TrackKind::Midi, vol: tr.vol, pan: tr.pan, sa: tr.send_a, sb: tr.send_b, audible: self.p.audible(t), monitor: tr.monitor, arm: tr.arm, fx: std::array::from_fn(|i| tr.fx.get(i).map_or(super::insert::InsertRt::default(), Insert::rt)) }
    }

    pub fn sync_tracks(&self) {
        for t in 0..TRACKS {
            self.push(Cmd::Track(t as u8, self.track_rt(t)));
        }
    }

    pub fn sync_slot(&self, t: usize, s: usize) {
        let rt = self.p.clip(t, s).and_then(|c| self.make_rt(c));
        self.push(Cmd::Slot(t as u8, s as u8, rt));
    }

    pub fn sync_arr(&self, t: usize) {
        let arr: Vec<ArrRt> = self.p.tracks[t].arr.iter().filter_map(|a| Some(ArrRt { start: a.start, len: a.len, offset: a.offset, clip: self.make_rt(&a.clip)? })).collect();
        self.push(Cmd::Arr(t as u8, arr.into()));
    }

    /// The audio thread's copy of a clip: its notes, lanes and the instrument slot it plays into, and the names of
    /// its dial lanes kept here under the build's serial so a dial value can be matched to its dial.
    pub fn make_rt(&self, clip: &Clip) -> Option<Arc<ClipRt>> {
        let rt = ClipRt::from_clip(clip)?;
        rt.route.store(self.resolve_device(clip.device.as_deref()), Ordering::Relaxed);
        let labels = ClipRt::dev_labels(clip);
        if !labels.is_empty() {
            let mut reg = self.dev_reg.borrow_mut();
            if reg.len() > 512 {
                let keep = rt.serial.saturating_sub(256);
                reg.retain(|k, _| *k >= keep);
            }
            reg.insert(rt.serial, DevReg { device: clip.device.clone(), labels });
        }
        Some(rt)
    }

    /// The note-bus slot of instrument `name`, or `NO_ROUTE` (the track's own) for none or an unknown one.
    pub fn resolve_device(&self, name: Option<&str>) -> usize {
        name.and_then(|n| self.notes.instrument_index(n)).unwrap_or(NO_ROUTE)
    }

    /// Instruments come and go (a copy of an app is made or removed): clips that name one are sent again when
    /// the slot a name resolves to has changed.
    fn refresh_device_routes(&mut self) {
        if Instant::now() < self.next_route_check {
            return;
        }
        self.next_route_check = Instant::now() + Duration::from_millis(250);
        let mut sig: Vec<(String, Option<usize>)> = Vec::new();
        for tr in &self.p.tracks {
            for c in tr.slots.iter().flatten().chain(tr.arr.iter().map(|a| &a.clip)) {
                if let Some(d) = c.device.as_ref() {
                    if !sig.iter().any(|(n, _)| n == d) {
                        sig.push((d.clone(), self.notes.instrument_index(d)));
                    }
                }
            }
        }
        sig.sort();
        if sig == self.dev_sig {
            return;
        }
        self.dev_sig = sig;
        for t in 0..TRACKS {
            for s in 0..SCENES {
                if self.p.clip(t, s).is_some_and(|c| c.device.is_some()) {
                    self.sync_slot(t, s);
                }
            }
            if self.p.tracks[t].arr.iter().any(|a| a.clip.device.is_some()) {
                self.sync_arr(t);
            }
        }
    }

    /// Points the engine's inputs at the track's audio source and note source.
    pub fn sync_inputs(&self, t: usize) {
        let tr = &self.p.tracks[t];
        let audio = tr.input.as_ref().and_then(|n| self.bus.index_of(n)).and_then(|i| self.bus.peek(i));
        self.push(Cmd::AudioIn(t as u8, if tr.kind == TrackKind::Audio { audio } else { None }));
        let midi = tr.rec_from.as_ref().map(|n| self.notes.tap(n));
        self.push(Cmd::MidiIn(t as u8, if tr.kind == TrackKind::Midi { midi } else { None }));
        self.sync_keys(t);
    }

    /// Sends the whole project to the engine (after a load or an undo).
    pub fn sync_all(&mut self) {
        self.clock.set_bpm(self.p.bpm as f32);
        self.clock.beats_per_bar.store(self.p.clock_beats(), Ordering::Relaxed);
        self.sync_globals();
        self.sync_tracks();
        for t in 0..TRACKS {
            for s in 0..SCENES {
                self.sync_slot(t, s);
            }
            self.sync_arr(t);
            self.sync_inputs(t);
            self.apply_instrument(t);
        }
        self.sync_mods();
    }

    fn apply_instrument(&self, t: usize) {
        let route = match &self.p.tracks[t].instrument {
            Some(name) => self.notes.instrument_index(name).unwrap_or(NONE),
            None => NONE,
        };
        self.routes[t].store(route, Ordering::Relaxed);
    }

    /// An edit to the project: snapshot first, so Undo can take it back.
    pub fn commit<R>(&mut self, f: impl FnOnce(&mut Project) -> R) -> R {
        self.hist.record(&self.p);
        self.dirty = true;
        f(&mut self.p)
    }

    /// As `commit`, but forgets the snapshot when `f` changed nothing.
    pub fn commit_if(&mut self, f: impl FnOnce(&mut Project) -> bool) -> bool {
        self.hist.record(&self.p);
        let changed = f(&mut self.p);
        if changed {
            self.dirty = true;
        } else {
            self.hist.cancel();
        }
        changed
    }

    pub fn undo(&mut self) -> bool {
        match self.hist.undo(&self.p) {
            Some(prev) => {
                self.p = prev;
                self.after_restore("Undone");
                true
            }
            None => {
                self.status = "Nothing to undo".into();
                false
            }
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.hist.redo(&self.p) {
            Some(next) => {
                self.p = next;
                self.after_restore("Redone");
                true
            }
            None => {
                self.status = "Nothing to redo".into();
                false
            }
        }
    }

    fn after_restore(&mut self, msg: &str) {
        self.dirty = true;
        self.sel.0 = self.sel.0.min(TRACKS - 1);
        self.sync_all();
        self.status = msg.into();
    }

    // ------------------------------------------------------------- transport

    pub fn playing(&self) -> bool {
        self.clock.running()
    }

    pub fn play(&mut self) {
        if !self.clock.running() {
            self.clock.start();
        }
        self.status = "Playing".into();
    }

    pub fn stop(&mut self) {
        if self.arr_rec {
            self.set_arr_record(false);
        }
        self.clock.stop();
        self.status = "Stopped".into();
    }

    pub fn toggle_play(&mut self) {
        if self.clock.running() {
            self.stop();
        } else {
            self.play();
        }
    }

    pub fn set_bpm(&mut self, bpm: f64) {
        let bpm = bpm.clamp(crate::clock::MIN_BPM as f64, crate::clock::MAX_BPM as f64);
        self.p.bpm = bpm;
        self.clock.set_bpm(bpm as f32);
        self.dirty = true;
    }

    /// Four taps in a row set the tempo from their spacing.
    pub fn tap_tempo(&mut self) {
        let now = Instant::now();
        if self.taps.last().is_some_and(|t| now.duration_since(*t) > Duration::from_millis(2000)) {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 6 {
            self.taps.remove(0);
        }
        if self.taps.len() >= 2 {
            let span = self.taps.last().unwrap().duration_since(self.taps[0]).as_secs_f64() / (self.taps.len() - 1) as f64;
            if span > 0.0 {
                self.set_bpm(60.0 / span);
                self.status = format!("Tap tempo {:.1} BPM", self.p.bpm);
            }
        } else {
            self.status = "Tap again for tempo".into();
        }
    }

    /// The signature's top number: 2-7 over 4, 2-12 over 8.
    pub fn set_beats_per_bar(&mut self, n: u8) {
        let max = if self.p.beat_unit == 8 { 12 } else { 7 };
        self.p.beats_per_bar = n.clamp(2, max);
        self.clock.beats_per_bar.store(self.p.clock_beats(), Ordering::Relaxed);
        self.sync_globals();
        self.dirty = true;
    }

    /// x/4 <-> x/8. The bar gets half as long over 8 (6/8 is three quarter-note beats).
    pub fn toggle_beat_unit(&mut self) {
        self.p.beat_unit = if self.p.beat_unit == 8 { 4 } else { 8 };
        let n = self.p.beats_per_bar;
        self.set_beats_per_bar(n);
        self.status = format!("Time signature {} ({} beats a bar)", self.p.sig_label(), self.p.bar());
    }

    /// Names track `t` (kept to 12 characters so it fits its header; empty = the default).
    pub fn rename_track(&mut self, t: usize, name: &str) {
        let name: String = name.trim().chars().take(12).collect();
        let name = if name.is_empty() { Track::new(t, self.p.tracks[t].kind).name } else { name };
        if self.p.tracks[t].name != name {
            self.commit(|p| p.tracks[t].name = name);
        }
    }

    /// Removes the automation points of lane `id` between two beats of clip (t, s).
    pub fn cut_lane(&mut self, t: usize, s: usize, id: &LaneId, a: f64, b: f64) -> usize {
        let mut n = 0;
        self.edit_clip(t, s, |c| {
            if let Some(l) = c.auto.iter_mut().find(|l| l.param == id.param && l.dev == id.dev) {
                n = l.cut(a, b);
            }
            if n > 0 {
                c.prune_lanes();
            }
            n > 0
        });
        self.status = if n > 0 { format!("Cut {n} automation points") } else { "No automation points there".into() };
        n
    }

    pub fn cut_auto(&mut self, t: usize, s: usize, param: AutoParam, a: f64, b: f64) -> usize {
        self.cut_lane(t, s, &LaneId::builtin(param), a, b)
    }

    /// Bounces the note clip (t, s) to an audio clip: the track's instrument is recorded
    /// (from its audio output) on a free audio track while the clip plays one pass from a
    /// bar line. The note track is unchanged; the audio lands in a new slot and loops.
    pub fn bounce_note_clip(&mut self, t: usize, s: usize) -> bool {
        self.bounce_inner(t, s, &[]).is_some()
    }

    /// BOUNCE for every note clip of scene `s`: each goes to its own free audio track and they all start on the
    /// same bar line, so the scene lands as audio and can be placed on the arrangement (and so is in the mixdown).
    pub fn bounce_scene(&mut self, s: usize) -> usize {
        let mut used: Vec<usize> = Vec::new();
        let mut said = String::new();
        for t in 0..TRACKS {
            if self.p.clip(t, s).is_some_and(|c| c.is_midi()) {
                if let Some(a) = self.bounce_inner(t, s, &used) {
                    used.push(a);
                } else {
                    said = self.status.clone();
                }
            }
        }
        match (used.len(), said.is_empty()) {
            (0, true) => self.status = "Scene has no note clips to bounce".into(),
            (0, false) => self.status = said,
            (n, true) => self.status = format!("Bouncing {n} note clips of scene {} to audio tracks", s + 1),
            (n, false) => self.status = format!("Bounced {n}; one was skipped: {said}"),
        }
        used.len()
    }

    fn bounce_inner(&mut self, t: usize, s: usize, avoid: &[usize]) -> Option<usize> {
        let Some(clip) = self.p.clip(t, s).filter(|c| c.is_midi()) else {
            self.status = "Select a note clip to bounce".into();
            return None;
        };
        let len = clip.len_beats();
        // The clip's own instrument, else the track's.
        let inst = match clip.device.clone().filter(|d| self.notes.instrument_index(d).is_some()) {
            Some(d) => d,
            None => self.instrument_label(t),
        };
        if inst == "no instrument" {
            self.status = "Pick this track's instrument (PLAYS INTO on MIXER) to bounce it".into();
            return None;
        }
        let sources = self.audio_sources();
        let Some(src) = sources.iter().find(|n| n.eq_ignore_ascii_case(&inst)).cloned() else {
            self.status = format!("{inst} has no audio on the bus to record");
            return None;
        };
        if self.p.count_in {
            self.status = "Turn CNT-IN off to bounce (the note clip and the take must start together)".into();
            return None;
        }
        // An audio track with this slot free, preferring one already listening to the instrument.
        let pick = |same: bool| (0..TRACKS).find(|&a| !avoid.contains(&a) && self.p.tracks[a].kind == TrackKind::Audio && self.p.clip(a, s).is_none() && (!same || self.p.tracks[a].input.as_deref() == Some(src.as_str())));
        let Some(a) = pick(true).or_else(|| pick(false)) else {
            self.status = format!("No audio track has slot {} free", s + 1);
            return None;
        };
        if self.state(a, s) != EMPTY {
            self.status = "That audio slot is busy".into();
            return None;
        }
        if self.p.tracks[a].input.as_deref() != Some(src.as_str()) {
            self.p.tracks[a].input = Some(src.clone());
            self.dirty = true;
            self.sync_inputs(a);
        }
        if !self.p.tracks[a].arm {
            self.set_arm(a, true);
        }
        let bar = self.p.bar();
        let bars = (len / bar).ceil().max(1.0) as u32;
        let buf = vec![0.0f32; self.rec_frames(bars)].into_boxed_slice();
        if !self.clock.running() {
            self.clock.start();
        }
        // Both start at the next bar line. The engine reads the two commands in the same
        // block, so the two quantised starts share that line.
        self.push(Cmd::RecAudio { t: a as u8, s: s as u8, buf, bars, q: bar });
        self.push(Cmd::Launch { t: t as u8, s: s as u8, q: bar, at: None });
        self.status = format!("Bouncing {inst} to track {} slot {} ({bars} bars)", a + 1, s + 1);
        Some(a)
    }

    /// Punch on/off, and its window: `which` 0 = in, 1 = out, one beat at a time.
    pub fn toggle_punch(&mut self) {
        self.p.punch_on = !self.p.punch_on;
        self.dirty = true;
        self.status = if self.p.punch_on { format!("Punch on: a take keeps beats {:.0} to {:.0} of the clip, and arrangement recording keeps those beats of the song", self.p.punch_in, self.p.punch_out) } else { "Punch off: a take keeps the whole pass".into() };
    }

    pub fn step_punch(&mut self, which: u8, d: i32) {
        let max = MAX_CLIP_BARS as f64 * self.p.bar();
        if which == 0 {
            self.p.punch_in = (self.p.punch_in + d as f64).clamp(0.0, (self.p.punch_out - 1.0).max(0.0));
        } else {
            self.p.punch_out = (self.p.punch_out + d as f64).clamp(self.p.punch_in + 1.0, max);
        }
        self.dirty = true;
        self.status = format!("Punch window: beat {:.0} to {:.0}{}", self.p.punch_in, self.p.punch_out, if self.p.punch_on { "" } else { " (punch is off)" });
    }

    /// Swing 50 (straight) to 75 percent, applied to note clips by the engine.
    pub fn set_swing(&mut self, v: i32) {
        self.p.swing = v.clamp(50, 75) as u8;
        self.sync_globals();
        self.status = if self.p.swing == 50 { "Swing off (straight 16ths)".into() } else { format!("Swing {}%", self.p.swing) };
        self.dirty = true;
    }

    /// The returns from a knob: 0 reverb return, 1 reverb size, 2 delay return, 3 delay time (a slider fraction),
    /// 4 delay feedback (a fraction of its range). The same values the MIXER sliders set.
    pub fn set_fx(&mut self, which: u8, f: f32) {
        let f = f.clamp(0.0, 1.0);
        match which {
            0 => self.p.reverb_level = f,
            1 => self.p.reverb_size = f,
            2 => self.p.delay_level = f,
            3 => self.p.delay_beats = super::ui::delay_beats_from(f),
            _ => self.p.delay_fb = f * 0.95,
        }
        self.dirty = true;
        self.sync_globals();
    }

    pub fn step_quant(&mut self, dir: i32) {
        self.p.quant = self.p.quant.step(dir);
        self.status = format!("Launch quantize {}", self.p.quant.label());
        self.dirty = true;
    }

    pub fn toggle_metronome(&mut self) {
        self.p.metronome = !self.p.metronome;
        self.sync_globals();
        self.status = format!("Metronome {}", if self.p.metronome { "on" } else { "off" });
    }

    pub fn toggle_count_in(&mut self) {
        self.p.count_in = !self.p.count_in;
        self.sync_globals();
        self.status = format!("Count-in {}", if self.p.count_in { "on" } else { "off" });
    }

    /// Bars a new recording runs for: 1, 2, 4, 8, or free (0).
    pub fn step_rec_bars(&mut self, dir: i32) {
        const CHOICES: [u32; 5] = [1, 2, 4, 8, 0];
        let i = CHOICES.iter().position(|b| *b == self.p.rec_bars).unwrap_or(1) as i32;
        self.p.rec_bars = CHOICES[(i + dir).rem_euclid(5) as usize];
        self.status = if self.p.rec_bars == 0 { "Record length: free (to the bar line you stop on)".into() } else { format!("Record length {} bar{}", self.p.rec_bars, if self.p.rec_bars == 1 { "" } else { "s" }) };
        self.dirty = true;
    }

    pub fn toggle_loop(&mut self) {
        self.p.loop_on = !self.p.loop_on;
        self.sync_globals();
        self.dirty = true;
    }

    /// Sets the arrangement loop region (beats), snapped to bars, at least one bar.
    pub fn set_loop_region(&mut self, a: f64, b: f64) {
        let bar = self.p.bar();
        let a = (a / bar).round().max(0.0) * bar;
        let b = ((b / bar).round() * bar).max(a + bar);
        self.p.loop_a = a;
        self.p.loop_b = b;
        self.sync_globals();
        self.dirty = true;
    }

    // --------------------------------------------------------------- session

    pub fn launch_quant(&self, t: usize, s: usize) -> f64 {
        self.p.clip(t, s).and_then(|c| c.quant).unwrap_or(self.p.quant).beats(self.p.bar())
    }

    pub fn state(&self, t: usize, s: usize) -> u8 {
        self.link.state_of(t, s)
    }

    pub fn launch(&mut self, t: usize, s: usize) {
        if self.p.clip(t, s).is_none() {
            return;
        }
        if !self.clock.running() {
            self.clock.start();
        }
        self.arr_on[t] = false;
        let q = self.launch_quant(t, s);
        self.push(Cmd::Launch { t: t as u8, s: s as u8, q, at: None });
    }

    pub fn stop_track(&mut self, t: usize) {
        self.arr_on[t] = false;
        let q = self.p.quant.beats(self.p.bar());
        self.push(Cmd::Stop { t: t as u8, q });
    }

    pub fn launch_scene(&mut self, s: usize) {
        self.sel.1 = s;
        let mut n = 0;
        for t in 0..TRACKS {
            if self.p.clip(t, s).is_some() {
                self.launch(t, s);
                n += 1;
            }
        }
        self.status = if n == 0 { format!("Scene {} is empty", s + 1) } else { format!("Scene {} launched", s + 1) };
    }

    pub fn stop_all(&mut self) {
        self.arr_on = [false; TRACKS];
        self.push(Cmd::StopAll);
        self.status = "All clips stopped".into();
    }

    /// What a tap on slot (t, s) does: select it, then launch, stop or record.
    pub fn tap_slot(&mut self, t: usize, s: usize) {
        self.sel = (t, s);
        let st = self.state(t, s);
        match st {
            EMPTY => {
                if self.p.tracks[t].arm {
                    self.start_record(t, s);
                } else if self.p.tracks[t].kind == TrackKind::Midi {
                    self.new_clip(t, s);
                } else {
                    self.status = "Empty. Arm this track to record into it".into();
                }
            }
            RECORDING | REC_QUEUED => self.stop_record(t),
            PLAYING => self.stop_track(t),
            QUEUED | STOP_QUEUED => {
                let q = 0.0;
                self.push(Cmd::Stop { t: t as u8, q });
            }
            _ => self.launch(t, s),
        }
    }

    fn rec_frames(&self, bars: u32) -> usize {
        let sr = self.link.sr.load(Ordering::Relaxed).max(8000) as f64;
        let bars = if bars == 0 { FREE_BARS } else { bars } as f64;
        let secs = bars * self.p.bar() * 60.0 / (self.p.bpm.max(30.0) * 0.8);
        (secs * sr) as usize + 8192
    }

    /// Starts recording into slot (t, s) of an armed track.
    pub fn start_record(&mut self, t: usize, s: usize) -> bool {
        let tr = &self.p.tracks[t];
        if !tr.arm {
            self.status = "Arm the track first".into();
            return false;
        }
        let q = self.launch_quant(t, s).max(self.p.bar());
        match tr.kind {
            TrackKind::Audio => {
                if tr.input.is_none() {
                    self.status = "Pick this track's input first (MIX view)".into();
                    return false;
                }
                // A playing audio clip is overdubbed: one pass, layered onto the clip.
                let over = self.p.clip(t, s).and_then(|c| c.as_audio()).filter(|_| self.state(t, s) == PLAYING && self.clock.running()).map(|a| a.len_beats());
                if self.p.clip(t, s).is_some() && over.is_none() {
                    self.status = "Launch the clip, then record to overdub it (or use an empty slot)".into();
                    return false;
                }
                let bars = match over {
                    Some(len) => (len / self.p.bar()).ceil().max(1.0) as u32,
                    None => self.p.rec_bars,
                };
                let buf = vec![0.0f32; self.rec_frames(bars)].into_boxed_slice();
                if !self.clock.running() {
                    self.clock.start();
                }
                self.push(Cmd::RecAudio { t: t as u8, s: s as u8, buf, bars, q });
                self.status = if over.is_some() {
                    "Overdubbing at the clip's next loop".to_string()
                } else if self.p.rec_bars == 0 {
                    format!("Recording {} at the next bar (free length stops at {FREE_BARS} bars)", self.p.tracks[t].input.clone().unwrap_or_default())
                } else {
                    format!("Recording {} at the next bar", self.p.tracks[t].input.clone().unwrap_or_default())
                };
                true
            }
            TrackKind::Midi => {
                let playing_here = self.state(t, s) == PLAYING;
                let overdub = self.p.clip(t, s).is_some_and(|c| c.is_midi()) && playing_here;
                if self.p.clip(t, s).is_some() && !overdub {
                    self.status = "Launch the clip, then record to overdub it".into();
                    return false;
                }
                if !self.clock.running() {
                    self.clock.start();
                }
                let len = if overdub { self.p.clip(t, s).map(|c| c.len_beats()).unwrap_or(self.p.bar()) } else { self.p.bar() };
                self.push(Cmd::RecMidi { t: t as u8, s: s as u8, notes: Vec::with_capacity(MAX_NOTES), bars: self.p.rec_bars, len, q, overdub });
                self.status = if overdub { "Overdubbing".into() } else { "Recording notes at the next bar".into() };
                true
            }
        }
    }

    pub fn stop_record(&mut self, t: usize) {
        self.push(Cmd::StopRec { t: t as u8 });
        self.status = "Recording ends at the bar line".into();
    }

    /// Overdub into whatever MIDI clips are playing on armed tracks (the OVR button).
    pub fn overdub_playing(&mut self) {
        let mut any = false;
        for t in 0..TRACKS {
            let slot = self.link.playing[t].load(Ordering::Relaxed);
            if slot >= 0 && self.p.tracks[t].arm {
                let s = slot as usize;
                if self.state(t, s) == PLAYING {
                    any |= self.start_record(t, s);
                } else if matches!(self.state(t, s), RECORDING | REC_QUEUED) {
                    self.stop_record(t);
                    any = true;
                }
            }
        }
        if !any {
            self.status = "Arm a track and launch one of its clips to overdub".into();
        }
    }

    // ----------------------------------------------------------------- clips

    pub fn new_clip(&mut self, t: usize, s: usize) -> bool {
        let bars = if self.p.rec_bars == 0 { 1 } else { self.p.rec_bars };
        let made = self.commit_if(|p| p.new_midi_clip(t, s, bars));
        if made {
            self.sync_slot(t, s);
            self.status = "New note clip".into();
        } else {
            self.status = "Only an empty slot on a note track takes a new clip".into();
        }
        made
    }

    pub fn delete_clip(&mut self, t: usize, s: usize) -> bool {
        if self.p.clip(t, s).is_none() {
            return false;
        }
        self.commit(|p| p.put(t, s, None));
        self.sync_slot(t, s);
        self.status = "Clip deleted".into();
        true
    }

    pub fn duplicate_clip(&mut self, t: usize, s: usize) -> Option<usize> {
        let mut dest = None;
        self.commit_if(|p| {
            dest = p.duplicate(t, s);
            dest.is_some()
        });
        if let Some(d) = dest {
            self.sync_slot(t, d);
            self.sel = (t, d);
            self.status = "Clip duplicated".into();
        } else {
            self.status = "No free slot on this track".into();
        }
        dest
    }

    /// Edits the clip in slot (t, s); undoable; the engine gets the new content.
    pub fn edit_clip(&mut self, t: usize, s: usize, f: impl FnOnce(&mut Clip) -> bool) -> bool {
        let changed = self.commit_if(|p| p.clip_mut(t, s).is_some_and(f));
        if changed {
            self.sync_slot(t, s);
        }
        changed
    }

    pub fn clear_clip_notes(&mut self, t: usize, s: usize) -> bool {
        self.edit_clip(t, s, |c| match c.as_midi_mut() {
            Some(m) if !m.notes.is_empty() => {
                m.notes.clear();
                true
            }
            _ => false,
        })
    }

    // ---------------------------------------------------------------- mixer

    pub fn set_vol(&mut self, t: usize, v: f32) {
        self.p.tracks[t].vol = v.clamp(0.0, 1.5);
        self.dirty = true;
        self.push(Cmd::Track(t as u8, self.track_rt(t)));
        self.record_auto(t, AutoParam::Vol, self.p.tracks[t].vol);
        self.learned(ModDst::Vol(t as u8));
    }

    pub fn set_pan(&mut self, t: usize, v: f32) {
        self.p.tracks[t].pan = v.clamp(-1.0, 1.0);
        self.dirty = true;
        self.push(Cmd::Track(t as u8, self.track_rt(t)));
        self.record_auto(t, AutoParam::Pan, self.p.tracks[t].pan);
        self.learned(ModDst::Pan(t as u8));
    }

    pub fn set_send(&mut self, t: usize, which: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        if which == 0 {
            self.p.tracks[t].send_a = v;
        } else {
            self.p.tracks[t].send_b = v;
        }
        self.dirty = true;
        self.push(Cmd::Track(t as u8, self.track_rt(t)));
        self.record_auto(t, if which == 0 { AutoParam::SendA } else { AutoParam::SendB }, v);
        self.learned(if which == 0 { ModDst::SendA(t as u8) } else { ModDst::SendB(t as u8) });
    }

    pub fn set_master(&mut self, v: f32) {
        self.p.master = v.clamp(0.0, 1.5);
        self.dirty = true;
        self.sync_globals();
    }

    pub fn toggle_mute(&mut self, t: usize) {
        self.p.tracks[t].mute = !self.p.tracks[t].mute;
        self.dirty = true;
        self.sync_tracks();
    }

    pub fn toggle_solo(&mut self, t: usize) {
        self.p.tracks[t].solo = !self.p.tracks[t].solo;
        self.dirty = true;
        self.sync_tracks();
    }

    pub fn toggle_monitor(&mut self, t: usize) {
        self.p.tracks[t].monitor = !self.p.tracks[t].monitor;
        self.dirty = true;
        self.sync_tracks();
    }

    /// Arms a track. Audio tracks mirror into the shared `StudioLink`, so the Mixer's ● agrees.
    pub fn set_arm(&mut self, t: usize, on: bool) {
        let tr = &mut self.p.tracks[t];
        tr.arm = on;
        let name = tr.input.clone();
        self.dirty = true;
        self.sync_tracks();
        if let (Some(link), Some(name), TrackKind::Audio) = (&self.link_armed, name, self.p.tracks[t].kind) {
            if link.is_armed(&name) != on {
                link.toggle_arm(&name);
            }
        }
        if on && self.p.tracks[t].kind == TrackKind::Midi {
            self.follow_live_route();
        }
    }

    pub fn toggle_arm(&mut self, t: usize) {
        let on = !self.p.tracks[t].arm;
        self.set_arm(t, on);
    }

    pub fn set_kind(&mut self, t: usize, kind: TrackKind) -> bool {
        let ok = self.commit_if(|p| p.set_kind(t, kind) && p.tracks[t].kind == kind);
        if ok {
            self.sync_tracks();
            self.sync_inputs(t);
        } else {
            self.status = "A track with clips keeps its kind".into();
        }
        ok
    }

    /// Audio sources a track can record (every app's output).
    pub fn audio_sources(&self) -> Vec<String> {
        self.bus.names().into_iter().filter(|n| !n.starts_with("Studio")).collect()
    }

    pub fn step_input(&mut self, t: usize, dir: i32) {
        let names = self.audio_sources();
        if names.is_empty() {
            self.status = "No app is making sound to record yet".into();
            return;
        }
        let cur = self.p.tracks[t].input.as_ref().and_then(|n| names.iter().position(|x| x == n));
        // None, then every source in turn.
        let n = names.len() as i32 + 1;
        let i = cur.map(|c| c as i32 + 1).unwrap_or(0);
        let next = (i + dir).rem_euclid(n);
        self.p.tracks[t].input = if next == 0 { None } else { Some(names[next as usize - 1].clone()) };
        self.dirty = true;
        self.sync_inputs(t);
        self.status = format!("Track {} records {}", t + 1, self.p.tracks[t].input.clone().unwrap_or_else(|| "nothing".into()));
    }

    /// Note sources a MIDI track can record (the Studio's own, then every other app's).
    pub fn note_sources(&self) -> Vec<String> {
        let mut v: Vec<String> = self.notes.sources().into_iter().map(|(n, _, _)| n).filter(|n| !n.starts_with("Studio T")).collect();
        v.sort_by_key(|n| (n != LIVE, n.clone()));
        v
    }

    pub fn step_rec_from(&mut self, t: usize, dir: i32) {
        let names = self.note_sources();
        if names.is_empty() {
            return;
        }
        // Nothing picked yet (or the picked source is gone): the first step in either direction lands on an end
        // of the list, so "+" reaches Studio Live (the pads and a MIDI keyboard) at once instead of skipping it.
        let cur = self.p.tracks[t].rec_from.as_ref().and_then(|n| names.iter().position(|x| x == n));
        let next = match cur {
            Some(c) => (c as i32 + dir).rem_euclid(names.len() as i32) as usize,
            None if dir >= 0 => 0,
            None => names.len() - 1,
        };
        self.p.tracks[t].rec_from = Some(names[next].clone());
        self.dirty = true;
        self.sync_inputs(t);
        self.status = format!("Track {} records notes from {}", t + 1, names[next]);
    }

    pub fn step_instrument(&mut self, t: usize, dir: i32) {
        let cur = self.routes[t].load(Ordering::Relaxed);
        let next = self.notes.step_route(cur, dir, "studio", false);
        self.routes[t].store(next, Ordering::Relaxed);
        self.read_routes();
        self.follow_live_route();
        self.status = format!("Track {} plays {}", t + 1, self.instrument_label(t));
    }

    /// The SOURCE panel: track `t` plays instrument slot `idx` (None = nothing) and is heard through the audio
    /// source `tap` (what FOLLOW, ENV and sidechain keys read). A track that was an audio track becomes a note track.
    pub fn pick_source(&mut self, t: usize, idx: Option<usize>, tap: Option<String>) {
        if t >= TRACKS {
            return;
        }
        if self.p.tracks[t].kind != TrackKind::Midi {
            self.set_kind(t, TrackKind::Midi);
        }
        self.routes[t].store(idx.unwrap_or(NONE), Ordering::Relaxed);
        self.read_routes();
        self.follow_live_route();
        self.set_track_tap(t, tap);
        self.status = format!("Track {} plays {}", t + 1, self.instrument_label(t));
    }

    pub fn instrument_label(&self, t: usize) -> String {
        let r = self.routes[t].load(Ordering::Relaxed);
        if r == NONE {
            "no instrument".into()
        } else {
            self.notes.route_name(r)
        }
    }

    /// The routing pages (Patch map, Portal) can change a track's instrument; the project follows.
    fn read_routes(&mut self) {
        for t in 0..TRACKS {
            let r = self.routes[t].load(Ordering::Relaxed);
            let name = if r < crate::note_bus::MAX_INSTRUMENTS { Some(self.notes.route_name(r)) } else { None };
            if self.p.tracks[t].instrument != name {
                self.p.tracks[t].instrument = name;
                self.dirty = true;
            }
        }
    }

    /// The pads / MIDI keyboard play the instrument of the armed (else selected) note track.
    pub fn follow_live_route(&mut self) {
        let t = (0..TRACKS).find(|&t| self.p.tracks[t].arm && self.p.tracks[t].kind == TrackKind::Midi).or(Some(self.sel.0).filter(|t| self.p.tracks[*t].kind == TrackKind::Midi));
        let route = t.map(|t| self.routes[t].load(Ordering::Relaxed)).unwrap_or(NONE);
        self.live_route.store(route, Ordering::Relaxed);
    }

    /// Plays (or releases) a note on the live source: recorded if a note track is armed.
    pub fn live_note(&mut self, key: u8, vel: u8) {
        let k = key.min(127) as usize;
        if vel > 0 {
            if self.live_keys[k] == 0 {
                self.follow_live_route();
                self.live.note_on(key, vel);
            }
            self.live_keys[k] = vel;
        } else if self.live_keys[k] != 0 {
            self.live.note_off(key);
            self.live_keys[k] = 0;
        }
    }

    pub fn live_off(&mut self) {
        self.live.all_off();
        self.live_keys = [0; 128];
    }

    // -------------------------------------------------------------- automation

    /// Takes a control move for the playing clip of `t`, if automation recording is armed. The moves of one pass
    /// over the clip are collected and become breakpoints (smoothed and thinned) when the pass ends.
    pub fn record_auto(&mut self, t: usize, param: AutoParam, value: f32) {
        self.record_lane(t, LaneId::builtin(param), value);
    }

    pub fn record_lane(&mut self, t: usize, id: LaneId, value: f32) {
        if !self.auto_rec || !self.clock.running() || !value.is_finite() {
            return;
        }
        let slot = self.link.playing[t].load(Ordering::Relaxed);
        if slot < 0 {
            return;
        }
        let s = slot as usize;
        let phase = self.link.phase[t].get() as f64;
        let Some(len) = self.p.clip(t, s).map(|c| c.len_beats()) else { return };
        if len <= 0.0 {
            return;
        }
        let beat = phase * len;
        let (lo, hi) = id.range();
        let value = value.clamp(lo, hi);
        let i = match self.caps.iter().position(|c| c.t == t && c.s == s && c.id == id) {
            Some(i) => i,
            None => {
                self.caps.push(AutoCap { t, s, id, samples: Vec::new(), len });
                self.caps.len() - 1
            }
        };
        let cap = &mut self.caps[i];
        if let Some(last) = cap.samples.last().copied() {
            if beat < last.0 - len * 0.5 {
                // The clip came round again: one pass is done.
                self.finish_caps();
                self.auto_rec = false;
                return;
            }
            // A pause in the move is a plateau, not a slow ramp.
            if beat - last.0 > 0.25 {
                cap.samples.push((beat - 0.02, last.1));
            }
        }
        if cap.samples.len() < 8192 {
            cap.samples.push((beat, value));
        }
    }

    /// Turns what was captured into breakpoints in the clips (one undo step for the lot).
    pub fn finish_caps(&mut self) -> usize {
        let caps = std::mem::take(&mut self.caps);
        if caps.iter().all(|c| c.samples.len() < 2) {
            return 0;
        }
        self.hist.record(&self.p);
        let mut points = 0;
        let mut touched: Vec<(usize, usize)> = Vec::new();
        for cap in caps {
            let Some(c) = self.p.clip_mut(cap.t, cap.s) else { continue };
            let pts = thin_samples(&cap.samples, cap.id.range(), 0.012, 192);
            let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied()) else { continue };
            points += pts.len();
            c.lane_id_mut(&cap.id).merge(&pts, first.0, last.0);
            c.prune_lanes();
            if !touched.contains(&(cap.t, cap.s)) {
                touched.push((cap.t, cap.s));
            }
        }
        if points == 0 {
            self.hist.cancel();
            return 0;
        }
        self.dirty = true;
        for (t, s) in touched {
            self.sync_slot(t, s);
        }
        points
    }

    pub fn toggle_auto_rec(&mut self) {
        self.auto_rec = !self.auto_rec;
        if self.auto_rec {
            self.caps.clear();
            self.status = format!("Recording {}: move the control while the clip plays. One pass, or tap REC again", self.auto_id.label());
        } else {
            let n = self.finish_caps();
            self.status = if n > 0 { format!("Recorded {n} breakpoints") } else { "Automation recording off".into() };
        }
    }

    pub fn clear_auto(&mut self, t: usize, s: usize, param: AutoParam) -> bool {
        self.clear_lane(t, s, &LaneId::builtin(param))
    }

    pub fn clear_lane(&mut self, t: usize, s: usize, id: &LaneId) -> bool {
        self.edit_clip(t, s, |c| {
            let before = c.auto.len();
            c.auto.retain(|l| !(l.param == id.param && l.dev == id.dev));
            c.auto.len() != before
        })
    }

    /// Fills lane `id` of clip (t, s) with a preset shape over the whole clip (one undo step).
    pub fn lane_preset(&mut self, t: usize, s: usize, id: &LaneId, preset: Preset, cycles: u32, seed: u64) -> bool {
        let (lo, hi) = id.range();
        let ok = self.edit_clip(t, s, |c| {
            let len = c.len_beats();
            if len <= 0.0 {
                return false;
            }
            let (pts, curves) = preset.generate(len, cycles, lo, hi, seed);
            let l = c.lane_id_mut(id);
            l.points = pts;
            l.curves = curves;
            true
        });
        if ok {
            self.status = format!("{} on {}", preset.label(), id.label());
        }
        ok
    }

    /// Sets the shape of the segment after point `i` of lane `id`.
    pub fn lane_set_curve(&mut self, t: usize, s: usize, id: &LaneId, i: usize, curve: Curve) -> bool {
        self.edit_clip(t, s, |c| match c.auto.iter_mut().find(|l| l.param == id.param && l.dev == id.dev) {
            Some(l) => l.set_curve(i, curve),
            None => false,
        })
    }

    /// Takes breakpoint `i` off lane `id`.
    pub fn lane_remove_point(&mut self, t: usize, s: usize, id: &LaneId, i: usize) -> bool {
        self.edit_clip(t, s, |c| {
            let ok = c.auto.iter_mut().find(|l| l.param == id.param && l.dev == id.dev).is_some_and(|l| l.remove(i));
            c.prune_lanes();
            ok
        })
    }

    // ------------------------------------------------------------ arrangement

    pub fn set_arr_record(&mut self, on: bool) {
        if on == self.arr_rec {
            return;
        }
        let beat = self.clock.snap().beat;
        if on {
            self.hist.record(&self.p);
            self.arr_rec = true;
            self.arr_open = [None; TRACKS];
            for t in 0..TRACKS {
                let slot = self.link.playing[t].load(Ordering::Relaxed);
                if slot >= 0 {
                    let len = self.p.clip(t, slot as usize).map(|c| c.len_beats()).unwrap_or(0.0);
                    self.arr_open[t] = Some((slot as usize, beat, self.link.phase[t].get() as f64 * len));
                }
            }
            if !self.clock.running() {
                self.clock.start();
            }
            self.status = "Recording your launches into the arrangement".into();
        } else {
            for t in 0..TRACKS {
                self.close_arr_clip(t, beat);
            }
            self.arr_rec = false;
            for t in 0..TRACKS {
                self.sync_arr(t);
            }
            self.dirty = true;
            self.status = format!("Arrangement recorded ({} clips)", self.p.tracks.iter().map(|t| t.arr.len()).sum::<usize>());
        }
    }

    fn close_arr_clip(&mut self, t: usize, end: f64) {
        let Some((s, start, offset)) = self.arr_open[t].take() else { return };
        // With punch on, only what happens between the punch beats (counted on the arrangement) is kept.
        let (start, end, offset) = match self.p.punch_window() {
            Some((a, b)) => {
                let (ns, ne) = (start.max(a), end.min(b));
                (ns, ne, offset + (ns - start).max(0.0))
            }
            None => (start, end, offset),
        };
        let len = end - start;
        if len < 0.05 {
            return;
        }
        if let Some(clip) = self.p.clip(t, s).cloned() {
            self.p.arr_add(t, start, len, offset, clip);
        }
    }

    /// Makes the arrangement drive every track that has clips on its lane.
    pub fn arr_play(&mut self) {
        let mut any = false;
        for t in 0..TRACKS {
            let has = !self.p.tracks[t].arr.is_empty();
            self.arr_on[t] = has;
            any |= has;
            self.push(Cmd::ArrMode(t as u8, has));
        }
        if !any {
            self.status = "The arrangement is empty. Record a performance or place clips".into();
            return;
        }
        self.clock.start();
        self.status = "Playing the arrangement".into();
    }

    pub fn arr_edit(&mut self, t: usize, f: impl FnOnce(&mut Project) -> bool) -> bool {
        let changed = self.commit_if(f);
        if changed {
            self.sync_arr(t);
        }
        changed
    }

    /// Places session clip (t, s) on the arrangement at `start`, `bars` bars long.
    pub fn arr_insert(&mut self, t: usize, s: usize, start: f64, bars: u32) -> bool {
        let Some(clip) = self.p.clip(t, s).cloned() else {
            self.status = "Select a session clip to place".into();
            return false;
        };
        let bar = self.p.bar();
        let start = (start / bar).floor().max(0.0) * bar;
        let ok = self.arr_edit(t, |p| p.arr_add(t, start, bar * bars.max(1) as f64, 0.0, clip));
        if ok {
            self.status = "Clip placed on the arrangement".into();
        } else {
            self.status = "The lane is full".into();
        }
        ok
    }

    // ------------------------------------------------------------------ pump

    /// Once a frame (also off screen): takes, events, tempo, routes, links, autosave.
    pub fn pump(&mut self) {
        while let Some(e) = self.link.evt.pop() {
            match e {
                Evt::Retire(_) => {}
                Evt::Started { t, s, beat } => {
                    if self.arr_rec {
                        let t = t as usize;
                        self.close_arr_clip(t, beat);
                        self.arr_open[t] = Some((s as usize, beat, 0.0));
                    }
                }
                Evt::Stopped { t, s, beat } => {
                    if self.arr_rec {
                        let t = t as usize;
                        if self.arr_open[t].is_some_and(|o| o.0 == s as usize) {
                            self.close_arr_clip(t, beat);
                        }
                    }
                }
                Evt::AudioTake { t, s, buf, frames, start, beats } => self.audio_take(t as usize, s as usize, buf, frames, start, beats),
                Evt::MidiTake { t, s, notes, start, beats, overdub } => self.midi_take(t as usize, s as usize, notes, start, beats, overdub),
            }
        }
        // The Tempo app (or MIDI clock) may have moved the shared tempo.
        let bpm = self.clock.bpm() as f64;
        if (bpm - self.p.bpm).abs() > 0.005 {
            self.p.bpm = bpm;
            self.dirty = true;
        }
        let bpb = self.clock.beats_per_bar.load(Ordering::Relaxed).clamp(1, 12);
        if bpb != self.p.clock_beats() {
            // Someone else (the Tempo app) set a whole number of beats: take it as x/4.
            self.p.beats_per_bar = bpb;
            self.p.beat_unit = 4;
            self.sync_globals();
        }
        if self.arr_rec && !self.clock.running() {
            self.set_arr_record(false);
        }
        if self.auto_rec && !self.clock.running() && !self.caps.is_empty() {
            let n = self.finish_caps();
            self.status = format!("Recorded {n} breakpoints");
        }
        self.read_routes();
        self.refresh_device_routes();
        self.drive_devices();
        // Sources being recorded or monitored must stay awake: reading is what asks for them.
        if Instant::now() >= self.next_input_wake {
            self.next_input_wake = Instant::now() + Duration::from_millis(100);
            for t in 0..TRACKS {
                let tr = &self.p.tracks[t];
                if tr.kind == TrackKind::Audio && (tr.arm || tr.monitor) {
                    if let Some(i) = tr.input.as_ref().and_then(|n| self.bus.index_of(n)) {
                        let _ = self.bus.get(i);
                    }
                }
            }
        }

        self.wake_taps();
        self.mod_pump();
        if let Some((m, idx)) = &self.modbus {
            for i in 0..4 {
                if let Some(ix) = idx[i] {
                    m.set_source(ix, self.link.modv[i].get());
                }
            }
        }
        if let Some(h) = self.export.as_ref() {
            if h.is_finished() {
                let h = self.export.take().unwrap();
                self.status = match h.join() {
                    Ok(Ok(m)) => m,
                    Ok(Err(e)) => format!("Export failed: {e}"),
                    Err(_) => "Export failed".into(),
                };
            }
        }
        if self.dirty && self.last_autosave.elapsed() > Duration::from_secs(30) {
            self.last_autosave = Instant::now();
            if let Some(dir) = self.autosave.clone() {
                if super::persist::save(&self.p, &dir).is_ok() {
                    // Autosave is a safety net, not a save: the project stays "changed".
                }
            }
        }
    }

    fn audio_take(&mut self, t: usize, s: usize, buf: Box<[f32]>, frames: usize, start: f64, beats: f64) {
        if frames < 64 || beats <= 0.0 {
            self.status = "Nothing was recorded".into();
            return;
        }
        let sr = self.link.sr.load(Ordering::Relaxed).max(8000);
        if self.p.clip(t, s).is_some_and(|c| c.as_audio().is_some()) {
            self.audio_overdub_take(t, s, &buf[..frames.min(buf.len())], sr);
            return;
        }
        let mut samples = buf[..frames.min(buf.len())].to_vec();
        // Punch on: a first take keeps only the punch window too (the rest of the clip is silence).
        if let Some(win) = self.p.punch_window() {
            punch_mask(&mut samples, frames as f64 / beats, sr, win);
        }
        // The take lasted `beats` beats on the grid, whatever tempo it ran at.
        let src_bpm = beats * 60.0 * sr as f64 / frames as f64;
        let id = self.p.next_audio_id;
        let name = format!("{} {}", self.p.tracks[t].name, s + 1);
        let mut clip = Clip::audio(&name, AudioClip::from_take(Arc::new(AudioData { samples, rate: sr }), id, src_bpm));
        clip.looping = true;
        self.commit(|p| {
            p.next_audio_id += 1;
            p.put(t, s, Some(clip));
        });
        self.sync_slot(t, s);
        // The loop starts the moment the take ended.
        self.push(Cmd::Launch { t: t as u8, s: s as u8, q: 0.0, at: Some(start + beats) });
        self.arr_on[t] = false;
        self.status = format!("Recorded {} bars into slot {}", (beats / self.p.bar()).round() as i64, s + 1);
        self.link.state[t][s].store(PLAYING, Ordering::Relaxed);
    }

    /// Layers a take (one pass over the clip, recorded at the device rate) onto the audio
    /// clip in slot (t, s). The sum is a new sound (fresh id), so undo returns the old one.
    fn audio_overdub_take(&mut self, t: usize, s: usize, take: &[f32], sr: u32) {
        let id = self.p.next_audio_id;
        let win = self.p.punch_window();
        let merged = self.p.clip(t, s).and_then(|c| c.as_audio()).and_then(|a| overdub_mix_window(a, take, sr, win));
        let Some(data) = merged else {
            self.status = "Overdub caught nothing".into();
            return;
        };
        self.commit(|p| {
            p.next_audio_id += 1;
            if let Some(a) = p.clip_mut(t, s).and_then(|c| c.as_audio_mut()) {
                a.data = Some(Arc::new(data));
                a.data_id = id;
            }
        });
        self.sync_slot(t, s);
        self.status = "Overdubbed".into();
    }

    fn midi_take(&mut self, t: usize, s: usize, notes: Vec<Note>, start: f64, beats: f64, overdub: bool) {
        if overdub {
            let notes: Vec<Note> = match self.p.punch_window() {
                Some((a, b)) => notes.into_iter().filter(|n| n.start >= a - 1e-9 && n.start < b).collect(),
                None => notes,
            };
            let n = notes.len();
            let changed = self.edit_clip(t, s, |c| match c.as_midi_mut() {
                Some(m) => {
                    let room = MAX_NOTES.saturating_sub(m.notes.len());
                    m.notes.extend(notes.iter().take(room).copied());
                    m.sort();
                    !notes.is_empty()
                }
                None => false,
            });
            self.status = if changed { format!("Overdubbed {n} notes") } else { "Overdub caught no notes".into() };
            return;
        }
        let len = beats.max(self.p.bar());
        let mut m = MidiClip::empty(len);
        // Punch on: a first take keeps only the notes that start inside the punch window, as an overdub does.
        let notes: Vec<Note> = match self.p.punch_window() {
            Some((a, b)) => notes.into_iter().filter(|n| n.start >= a - 1e-9 && n.start < b).collect(),
            None => notes,
        };
        m.notes = notes;
        m.sort();
        let count = m.notes.len();
        let clip = Clip::midi(&format!("Clip {}", s + 1), m);
        self.commit(|p| p.put(t, s, Some(clip)));
        self.sync_slot(t, s);
        self.push(Cmd::Launch { t: t as u8, s: s as u8, q: 0.0, at: Some(start + beats) });
        self.arr_on[t] = false;
        self.link.state[t][s].store(PLAYING, Ordering::Relaxed);
        self.status = format!("Recorded {count} notes");
    }

    /// Whether anything needs the audio thread awake without the Studio on screen.
    // ------------------------------------------------------- drags & files

    /// Starts an edit that will be made in many small steps (a drag): one undo step for all of it.
    pub fn begin_edit(&mut self) {
        self.hist.record(&self.p);
    }

    /// Ends a `begin_edit`; an edit that changed nothing leaves no undo step.
    pub fn end_edit(&mut self, changed: bool) {
        if changed {
            self.dirty = true;
        } else {
            self.hist.cancel();
        }
    }

    /// The FILE list: the projects on the card (newest first), then the autosave when there is one.
    pub fn project_list(&self) -> Vec<String> {
        let mut v = super::persist::list_projects();
        if self.autosave.as_ref().is_some_and(|d| d.join("project.json").exists()) {
            v.push(super::persist::AUTOSAVE_ENTRY.to_string());
        }
        v
    }

    pub fn save_project(&mut self) -> bool {
        if self.dir.is_none() {
            // Not saved yet: never write over a project that is already on the card under this name.
            let name = super::persist::unused_name(&super::persist::projects_root(), &self.p.name);
            if name != self.p.name {
                self.p.name = name;
            }
        }
        let dir = self.dir.clone().unwrap_or_else(|| super::persist::project_dir(&self.p.name));
        match super::persist::save(&self.p, &dir) {
            Ok(()) => {
                self.status = format!("Saved {}", self.p.name);
                self.dir = Some(dir);
                self.dirty = false;
                true
            }
            Err(e) => {
                self.status = format!("Save failed: {e}");
                false
            }
        }
    }

    /// Saves under a fresh name ("Project 2", ...) so nothing is overwritten.
    pub fn save_as_new(&mut self) -> bool {
        let taken = super::persist::list_projects();
        let mut n = 1;
        let name = loop {
            let c = format!("Project {n}");
            if !taken.iter().any(|t| *t == super::persist::clean_name(&c)) {
                break c;
            }
            n += 1;
        };
        self.p.name = name;
        self.dir = None;
        self.save_project()
    }

    pub fn load_project(&mut self, name: &str) -> bool {
        let restoring = name == super::persist::AUTOSAVE_ENTRY;
        let src = if restoring {
            match self.autosave.clone() {
                Some(d) => d,
                None => {
                    self.status = "There is no autosave to restore".into();
                    return false;
                }
            }
        } else {
            super::persist::project_dir(name)
        };
        match super::persist::load(&src) {
            Ok((p, missing)) => {
                self.clock.stop();
                self.p = p;
                self.hist = History::new();
                self.arr_on = [false; TRACKS];
                self.arr_open = [None; TRACKS];
                self.arr_rec = false;
                self.auto_rec = false;
                self.caps.clear();
                // A restored autosave is not saved anywhere yet: SAVE puts it on the card under its name.
                self.dir = if restoring { None } else { Some(src) };
                self.sel = (0, 0);
                self.sync_all();
                self.dirty = restoring;
                self.status = if restoring { "Restored the autosave. SAVE to keep it".to_string() } else if missing > 0 { format!("Loaded {name} ({missing} sound files were missing)") } else { format!("Loaded {name}") };
                true
            }
            Err(e) => {
                self.status = format!("Load failed: {e}");
                false
            }
        }
    }

    pub fn new_project(&mut self) {
        self.clock.stop();
        let mut p = Project::default();
        p.bpm = self.clock.bpm() as f64;
        p.beats_per_bar = self.clock.beats_per_bar.load(Ordering::Relaxed).max(1);
        self.p = p;
        self.hist = History::new();
        self.arr_on = [false; TRACKS];
        self.arr_open = [None; TRACKS];
        self.arr_rec = false;
        self.dir = None;
        self.sel = (0, 0);
        self.sync_all();
        self.dirty = false;
        self.status = "New project".into();
    }

    /// Names the project (the SAVE after it writes a project of that name; the old folder stays as it was).
    pub fn rename_project(&mut self, name: &str) {
        let n: String = name.trim().chars().take(16).collect();
        if n.is_empty() {
            self.status = "A project needs a name".into();
            return;
        }
        self.p.name = n;
        self.dir = None;
        self.dirty = true;
        self.status = format!("Project is now \"{}\". SAVE writes it to the card", self.p.name);
    }

    /// A new project with something in it: 0 SKETCH PAD (empty, click and count-in on), 1 BEAT (90 BPM, swung),
    /// 2 HOUSE (124 BPM). The note clips play into an instrument only if a likely one is running; the status
    /// says when none is, so nothing is silent without a word.
    pub fn new_from_template(&mut self, k: u8) {
        self.new_project();
        let n = |start: f64, len: f64, key: u8, vel: u8| Note { start, len, key, vel };
        let set = |p: &mut Project, t: usize, s: usize, name: &str, notes: Vec<Note>| {
            if p.new_midi_clip(t, s, 1) {
                if let Some(c) = p.clip_mut(t, s) {
                    c.name = name.to_string();
                    if let Some(m) = c.as_midi_mut() {
                        m.notes = notes;
                    }
                }
            }
        };
        let mut p = self.p.clone();
        let label = match k {
            0 => {
                p.name = "Sketch".into();
                p.bpm = 100.0;
                p.metronome = true;
                p.count_in = true;
                "Sketch pad: click and count-in are on. Arm a track on MIXER, then tap a slot to record"
            }
            1 => {
                p.name = "Beat".into();
                p.bpm = 90.0;
                p.swing = 60;
                let mut d = vec![n(0.0, 0.2, 36, 110), n(1.5, 0.2, 36, 100), n(2.5, 0.2, 36, 105), n(1.0, 0.2, 38, 105), n(3.0, 0.2, 38, 105)];
                let mut h: Vec<Note> = (0..8).map(|i| n(i as f64 * 0.5, 0.1, 42, if i % 2 == 0 { 90 } else { 65 })).collect();
                d.append(&mut h);
                set(&mut p, 0, 0, "Beat A", d.clone());
                let mut e = d;
                e.extend((0..8).map(|i| n(i as f64 * 0.5 + 0.25, 0.1, 42, 50)));
                set(&mut p, 0, 1, "Beat B", e);
                set(&mut p, 1, 0, "Bass", vec![n(0.0, 0.75, 36, 100), n(1.5, 0.5, 36, 90), n(2.5, 0.5, 39, 95), n(3.25, 0.5, 41, 90)]);
                set(&mut p, 1, 1, "Bass B", vec![n(0.0, 0.75, 34, 100), n(1.5, 0.5, 34, 90), n(2.5, 0.5, 37, 95), n(3.25, 0.5, 39, 90)]);
                "Beat template: drums and a bass in scenes 1 and 2, swing 60 percent. Launch a scene (the > buttons)"
            }
            _ => {
                p.name = "House".into();
                p.bpm = 124.0;
                p.swing = 54;
                let mut d: Vec<Note> = (0..4).map(|i| n(i as f64, 0.2, 36, 112)).collect();
                d.extend([n(1.0, 0.2, 39, 100), n(3.0, 0.2, 39, 100)]);
                d.extend((0..4).map(|i| n(i as f64 + 0.5, 0.1, 42, 85)));
                set(&mut p, 0, 0, "Four floor", d);
                set(&mut p, 1, 0, "Offbeat bass", (0..4).map(|i| n(i as f64 + 0.5, 0.35, 38, 100)).collect());
                set(&mut p, 2, 0, "Stabs", vec![n(0.5, 0.25, 62, 90), n(0.5, 0.25, 65, 90), n(0.5, 0.25, 69, 90), n(2.5, 0.25, 60, 90), n(2.5, 0.25, 64, 90), n(2.5, 0.25, 67, 90)]);
                "House template: kick, bass and stabs in scene 1. Launch the scene"
            }
        };
        // Names that suit the notes; instruments only when one is there.
        if k > 0 {
            let want: [&[&str]; 3] = [&["Analog Drums", "Drums", "Pads"], &["Braids", "Plaits", "June60"], &["Rings", "Plaits", "June60"]];
            for (t, names) in want.iter().enumerate() {
                if let Some(nm) = names.iter().find(|nm| self.notes.instrument_index(nm).is_some()) {
                    p.tracks[t].instrument = Some((*nm).to_string());
                }
            }
            for (t, nm) in ["DRUMS", "BASS", "KEYS"].iter().enumerate() {
                if p.tracks[t].has_clips() {
                    p.tracks[t].name = (*nm).to_string();
                }
            }
        }
        let silent = k > 0 && p.tracks.iter().take(3).any(|t| t.has_clips() && t.instrument.is_none());
        self.clock.set_bpm(p.bpm as f32);
        self.p = p;
        self.sync_all();
        self.dirty = false;
        self.status = if silent { format!("{label}. No instrument is running yet: pick PLAYS INTO on MIXER") } else { label.to_string() };
    }

    /// Mixdown, a stem, or one clip, rendered offline through the real engine on a worker thread.
    pub fn export_audio(&mut self, what: super::persist::Render) {
        use super::persist::Render;
        if self.export.is_some() {
            self.status = "An export is still running".into();
            return;
        }
        let p = self.p.clone();
        let dir = self.dir.clone().unwrap_or_else(|| super::persist::project_dir(&p.name)).join("exports");
        let file = match what {
            Render::Mixdown => "mixdown.wav".to_string(),
            Render::Stem(t) => format!("stem_track{}.wav", t + 1),
            Render::Clip(t, s) => format!("clip_t{}_s{}.wav", t + 1, s + 1),
        };
        self.status = format!("Exporting {file}...");
        let left_out = super::persist::note_tracks_left_out(&p, &what);
        self.export = Some(std::thread::spawn(move || {
            let frames = super::persist::render(&p, what, 48_000)?;
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let path = dir.join(&file);
            super::persist::write_wav_stereo(&path, &frames, 48_000)?;
            let note = if left_out.is_empty() { String::new() } else { format!(" (note track {} not in it: BOUNCE to audio first)", left_out.iter().map(|t| (t + 1).to_string()).collect::<Vec<_>>().join(", ")) };
            Ok(format!("Exported {}{note}", path.display()))
        }));
    }

    /// The selected note clip as a standard MIDI file.
    pub fn export_midi(&mut self, t: usize, s: usize) -> bool {
        let Some(m) = self.p.clip(t, s).and_then(|c| c.as_midi()) else {
            self.status = "Select a note clip to export as .mid".into();
            return false;
        };
        let bytes = super::persist::smf_bytes(m, self.p.bpm);
        let dir = self.dir.clone().unwrap_or_else(|| super::persist::project_dir(&self.p.name)).join("exports");
        let path = dir.join(format!("clip_t{}_s{}.mid", t + 1, s + 1));
        match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, bytes)) {
            Ok(()) => {
                self.status = format!("Exported {}", path.display());
                true
            }
            Err(e) => {
                self.status = format!("Export failed: {e}");
                false
            }
        }
    }

    pub fn busy(&self) -> bool {
        let running = self.clock.running();
        let sounding = (0..TRACKS).any(|t| self.link.playing[t].load(Ordering::Relaxed) != -1 || (0..SCENES).any(|s| matches!(self.link.state_of(t, s), QUEUED | REC_QUEUED | RECORDING)));
        (running && (sounding || self.arr_on.iter().any(|a| *a))) || self.export.is_some() || self.link_armed.as_ref().is_some_and(|l| l.wanted())
    }
}

/// Silences everything of a first take outside the punch window (beats from the take's start, `per_beat` samples
/// long), with a 4 ms ramp at each edge so the punch does not click.
pub fn punch_mask(samples: &mut [f32], per_beat: f64, rate: u32, window: (f64, f64)) {
    let ramp = (0.004 * rate as f64 / per_beat.max(1.0)).max(1e-9);
    for (j, v) in samples.iter_mut().enumerate() {
        let beat = j as f64 / per_beat.max(1.0);
        *v *= (((beat - window.0) / ramp).min((window.1 - beat) / ramp)).clamp(0.0, 1.0) as f32;
    }
}

/// The clip's sound with `take` added on top: `take` is one pass over the clip's region
/// at `sr`, mixed in at the level it was heard (the clip's gain is divided out).
pub fn overdub_mix(a: &AudioClip, take: &[f32], sr: u32) -> Option<AudioData> {
    overdub_mix_window(a, take, sr, None)
}

/// As `overdub_mix`, but only the part of the clip between two beats (from its start) takes the new sound, with a
/// 4 ms ramp at each edge so a punch does not click.
pub fn overdub_mix_window(a: &AudioClip, take: &[f32], sr: u32, window: Option<(f64, f64)>) -> Option<AudioData> {
    let d = a.data.as_ref()?;
    if take.is_empty() {
        return None;
    }
    let per_beat = 60.0 / a.src_bpm.max(1.0) * d.rate as f64;
    let end_f = (a.end_b * per_beat).min(d.samples.len() as f64);
    let start_f = (a.start_b * per_beat).clamp(0.0, end_f);
    let region = end_f - start_f;
    if region < 2.0 {
        return None;
    }
    // A warped clip stretches its region over the loop, so the take (the loop) maps by
    // fraction; an unwarped one plays at its own rate, so it maps by time.
    let total = take.len() as f64;
    let g = 1.0 / a.gain.max(0.05);
    let mut out = d.samples.clone();
    for j in start_f.ceil() as usize..(end_f.floor() as usize).min(out.len()) {
        let x = j as f64 - start_f;
        let x = if a.reverse { region - 1.0 - x } else { x };
        let ti = if a.warp { x / region * total } else { x / d.rate as f64 * sr as f64 };
        let i0 = ti.floor();
        if i0 < 0.0 || i0 as usize >= take.len() {
            continue;
        }
        let i0 = i0 as usize;
        let fr = (ti - ti.floor()) as f32;
        let v0 = take[i0];
        let v1 = take.get(i0 + 1).copied().unwrap_or(v0);
        let w = match window {
            Some((wa, wb)) => {
                let beat = x / per_beat;
                let ramp = 0.004 * d.rate as f64 / per_beat;
                (((beat - wa) / ramp).min((wb - beat) / ramp)).clamp(0.0, 1.0) as f32
            }
            None => 1.0,
        };
        out[j] += (v0 + (v1 - v0) * fr) * g as f32 * w;
    }
    Some(AudioData { samples: out, rate: d.rate })
}

#[cfg(test)]
pub mod tests;
