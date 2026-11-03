//! The UI-thread half of the Studio: owns the project, turns every edit into
//! commands for the engine, and turns the engine's events (finished takes,
//! clip starts and stops) back into project changes. No drawing and no input
//! mapping in here, so all of it is tested headless against the real engine.

use super::engine::*;
use super::model::*;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NONE};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The note source the pads and a MIDI keyboard play through while a MIDI track is armed.
pub const LIVE: &str = "Studio Live";
/// Longest free-length recording, in bars.
pub const FREE_BARS: u32 = 8;

pub fn track_source(i: usize) -> String {
    format!("Studio T{}", i + 1)
}

pub fn mod_source(i: usize) -> String {
    format!("Studio: Auto {}", i + 1)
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
    pub auto_rec: bool,
    pub auto_param: AutoParam,
    auto_dirty: [Option<usize>; TRACKS],
    last_auto_sync: Instant,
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
    modbus: Option<(Arc<ModBus>, [Option<usize>; 4])>,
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
            auto_param: AutoParam::Vol,
            auto_dirty: [None; TRACKS],
            last_auto_sync: Instant::now(),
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
            link_armed: None,
            next_input_wake: Instant::now(),
        };
        s.sync_all();
        (s, outs)
    }

    // ------------------------------------------------------------------ sync

    fn push(&self, c: Cmd) {
        self.link.send(c);
    }

    pub fn globals(&self) -> Globals {
        let p = &self.p;
        Globals { bar: p.bar(), metronome: p.metronome, count_in: p.count_in, master: p.master, rev_size: p.reverb_size, rev_level: p.reverb_level, del_beats: p.delay_beats, del_fb: p.delay_fb, del_level: p.delay_level, loop_on: p.loop_on, loop_a: p.loop_a, loop_b: p.loop_b }
    }

    pub fn sync_globals(&self) {
        self.push(Cmd::Globals(self.globals()));
    }

    pub fn track_rt(&self, t: usize) -> TrackRt {
        let tr = &self.p.tracks[t];
        TrackRt { midi: tr.kind == TrackKind::Midi, vol: tr.vol, pan: tr.pan, sa: tr.send_a, sb: tr.send_b, audible: self.p.audible(t), monitor: tr.monitor, arm: tr.arm }
    }

    pub fn sync_tracks(&self) {
        for t in 0..TRACKS {
            self.push(Cmd::Track(t as u8, self.track_rt(t)));
        }
    }

    pub fn sync_slot(&self, t: usize, s: usize) {
        let rt = self.p.clip(t, s).and_then(ClipRt::from_clip);
        self.push(Cmd::Slot(t as u8, s as u8, rt));
    }

    pub fn sync_arr(&self, t: usize) {
        let arr: Vec<ArrRt> = self.p.tracks[t].arr.iter().filter_map(|a| Some(ArrRt { start: a.start, len: a.len, offset: a.offset, clip: ClipRt::from_clip(&a.clip)? })).collect();
        self.push(Cmd::Arr(t as u8, arr.into()));
    }

    /// Points the engine's inputs at the track's audio source and note source.
    pub fn sync_inputs(&self, t: usize) {
        let tr = &self.p.tracks[t];
        let audio = tr.input.as_ref().and_then(|n| self.bus.index_of(n)).and_then(|i| self.bus.peek(i));
        self.push(Cmd::AudioIn(t as u8, if tr.kind == TrackKind::Audio { audio } else { None }));
        let midi = tr.rec_from.as_ref().map(|n| self.notes.tap(n));
        self.push(Cmd::MidiIn(t as u8, if tr.kind == TrackKind::Midi { midi } else { None }));
    }

    /// Sends the whole project to the engine (after a load or an undo).
    pub fn sync_all(&mut self) {
        self.clock.set_bpm(self.p.bpm as f32);
        self.clock.beats_per_bar.store(self.p.beats_per_bar, Ordering::Relaxed);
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

    pub fn set_beats_per_bar(&mut self, n: u8) {
        self.p.beats_per_bar = n.clamp(2, 7);
        self.clock.beats_per_bar.store(self.p.beats_per_bar, Ordering::Relaxed);
        self.sync_globals();
        self.dirty = true;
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
                if self.p.clip(t, s).is_some() {
                    self.status = "That slot holds a clip. Delete it first, or use an empty slot".into();
                    return false;
                }
                let buf = vec![0.0f32; self.rec_frames(self.p.rec_bars)].into_boxed_slice();
                if !self.clock.running() {
                    self.clock.start();
                }
                self.push(Cmd::RecAudio { t: t as u8, s: s as u8, buf, bars: self.p.rec_bars, q });
                self.status = format!("Recording {} at the next bar", self.p.tracks[t].input.clone().unwrap_or_default());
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
            if slot >= 0 && self.p.tracks[t].arm && self.p.tracks[t].kind == TrackKind::Midi {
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
            self.status = "Arm a note track and launch a clip to overdub".into();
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
    }

    pub fn set_pan(&mut self, t: usize, v: f32) {
        self.p.tracks[t].pan = v.clamp(-1.0, 1.0);
        self.dirty = true;
        self.push(Cmd::Track(t as u8, self.track_rt(t)));
        self.record_auto(t, AutoParam::Pan, self.p.tracks[t].pan);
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
        let cur = self.p.tracks[t].rec_from.as_ref().and_then(|n| names.iter().position(|x| x == n)).unwrap_or(0) as i32;
        let next = (cur + dir).rem_euclid(names.len() as i32) as usize;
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

    /// Records a control move into the playing clip of `t`, if automation recording is on.
    pub fn record_auto(&mut self, t: usize, param: AutoParam, value: f32) {
        if !self.auto_rec || !self.clock.running() {
            return;
        }
        let slot = self.link.playing[t].load(Ordering::Relaxed);
        if slot < 0 {
            return;
        }
        let s = slot as usize;
        let phase = self.link.phase[t].get() as f64;
        let Some(clip) = self.p.clip_mut(t, s) else { return };
        let beat = phase * clip.len_beats();
        clip.lane_mut(param).record(beat, value);
        self.auto_dirty[t] = Some(s);
        self.dirty = true;
    }

    pub fn toggle_auto_rec(&mut self) {
        self.auto_rec = !self.auto_rec;
        if self.auto_rec {
            self.hist.record(&self.p);
            self.status = format!("Automation recording {}: move a control while a clip plays", self.auto_param.label());
        } else {
            for t in 0..TRACKS {
                if let Some(s) = self.auto_dirty[t].take() {
                    self.sync_slot(t, s);
                }
            }
            self.status = "Automation recording off".into();
        }
    }

    pub fn clear_auto(&mut self, t: usize, s: usize, param: AutoParam) -> bool {
        self.edit_clip(t, s, |c| {
            let before = c.auto.len();
            c.auto.retain(|l| l.param != param);
            c.auto.len() != before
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
        if bpb != self.p.beats_per_bar {
            self.p.beats_per_bar = bpb;
            self.sync_globals();
        }
        if self.arr_rec && !self.clock.running() {
            self.set_arr_record(false);
        }
        self.read_routes();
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
        // Automation recorded since the last push goes to the engine a few times a second.
        if self.last_auto_sync.elapsed() > Duration::from_millis(120) {
            self.last_auto_sync = Instant::now();
            for t in 0..TRACKS {
                if let Some(s) = self.auto_dirty[t].take() {
                    self.sync_slot(t, s);
                }
            }
        }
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
        let samples = buf[..frames.min(buf.len())].to_vec();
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

    fn midi_take(&mut self, t: usize, s: usize, notes: Vec<Note>, start: f64, beats: f64, overdub: bool) {
        if overdub {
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

    pub fn save_project(&mut self) -> bool {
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
        match super::persist::load(&super::persist::project_dir(name)) {
            Ok((p, missing)) => {
                self.clock.stop();
                self.p = p;
                self.hist = History::new();
                self.arr_on = [false; TRACKS];
                self.arr_open = [None; TRACKS];
                self.arr_rec = false;
                self.auto_rec = false;
                self.dir = Some(super::persist::project_dir(name));
                self.sel = (0, 0);
                self.sync_all();
                self.dirty = false;
                self.status = if missing > 0 { format!("Loaded {name} ({missing} sound files were missing)") } else { format!("Loaded {name}") };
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
        self.export = Some(std::thread::spawn(move || {
            let frames = super::persist::render(&p, what, 48_000)?;
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let path = dir.join(&file);
            super::persist::write_wav_stereo(&path, &frames, 48_000)?;
            Ok(format!("Exported {}", path.display()))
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

#[cfg(test)]
pub mod tests;
