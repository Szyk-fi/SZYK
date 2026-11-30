//! PODCAST: a recorder and mixer for a spoken show. Four mic channels, a call channel, music and sound pads go through
//! a channel strip each (high-pass, gate, compressor, de-esser, tone), a ducker that turns the music down under voices,
//! and a master limiter with a BS.1770 loudness meter; a mix-minus bus (everything but the call) goes back to the
//! guest. REC writes a 24-bit master and one file per live channel, with markers in the files and as a chapter list;
//! SHOW masters the take to a loudness target.
//!
//! * `dsp.rs`: biquad, gate, compressor, de-esser, tone, limiter, ducker, true peak, loudness (BS.1770-4).
//! * `params.rs`: the controls. `engine.rs`: shared state and the audio-thread engine. `pads.rs`: the pad sounds.
//! * `record.rs`: the multitrack recorder and its markers. `show.rs`: trim, master to target, waveform.
//! * `wide.rs`: the five panels on the wide canvas (ON AIR, MIX, PADS, PROCESS, SHOW).
//!
//! The feature set follows what the dedicated podcast desks do (per-channel voice processing, mix-minus, pads with
//! ducking, markers, a loudness target); every sound, number and picture here is original. See docs/PODCAST.md.

pub mod clean;
pub mod dsp;
pub mod engine;
pub mod mp3;
pub mod pads;
pub mod params;
pub mod record;
pub mod ride;
pub mod show;
pub mod wide;
pub mod slide;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod wide_tests;
#[cfg(test)]
mod extra_tests;
#[cfg(test)]
mod latency_tests;
#[cfg(test)]
mod mp3_quality_tests;
#[cfg(test)]
mod rec_quality_tests;

use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::ui_kit::wide_kit::{Out, Phase, WideCore};
use dsp::Measure;
use engine::{Proc, Processor, Shared};
use params::*;
use record::Recorder;
use ride::{Focus, Ride, Target};
use crate::platter::{Motor, Reading};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use wide::{Act, Kb, LastTake, Model, Paint};

pub const ID: &str = "podcast";
pub const APP_NAME: &str = "Podcast";
pub const MM_NAME: &str = "Podcast Mix-Minus";

type JobResult = Result<(Measure, Measure, f32), String>;
type Mp3Result = Result<Vec<mp3::Encoded>, String>;

pub struct PodcastApp {
    pub(crate) sh: Arc<Shared>,
    bus: Arc<AudioBus>,
    proc: Option<Box<dyn AudioProcessor>>,
    pub(crate) core: WideCore,
    /// The slide (`slide.rs`): the panels as one long slide with its own bar. `None`: the wide canvas (its own tests).
    pub(crate) slide: Option<slide::PcSlide>,
    at: usize,
    pub(crate) bank: usize,
    pub(crate) sel_pad: usize,
    pub(crate) sel_ch: usize,
    pub(crate) status: String,
    status_age: f32,
    secs: f32,
    ticks: u32,
    srcs: Vec<String>,
    src_touched: bool,
    recorder: Option<Recorder>,
    pub(crate) markers: Vec<f64>,
    marker_names: Vec<String>,
    armed: f32,
    pub(crate) last: Option<LastTake>,
    pub(crate) take_no: usize,
    left_min: u64,
    free: u64,
    low_warned: bool,
    /// the tests' card: when set, this many bytes are free
    pub(crate) free_override: Option<Arc<std::sync::atomic::AtomicU64>>,
    live_stems: usize,
    pub(crate) root: PathBuf,
    pub(crate) show_name: String,
    busy: Arc<AtomicBool>,
    job: Arc<Mutex<Option<JobResult>>>,
    prev_pad: [bool; 16],
    wide_tap: Option<(usize, f32)>,
    own: [usize; 2],
    pub(crate) kb: Option<Kb>,
    pub(crate) kb_buf: String,
    ft: Option<FaderTouch>,
    last_fader_tap: Option<(usize, f32)>,
    fine_held: bool,
    // the platter rides the focused control (ride.rs)
    pub(crate) focus: Focus,
    ride: Ride,
    motor: Motor,
    // the show and episode names the MP3 tags carry, and the MP3 job
    pub(crate) episode: String,
    pub(crate) mp3_prog: Arc<mp3::Progress>,
    pub(crate) mp3_busy: Arc<AtomicBool>,
    mp3_job: Arc<Mutex<Option<Mp3Result>>>,
}

/// A finger on a fader: it moves the level relative to where it came down (or, with touch-arm on, where it settled).
#[derive(Clone, Copy, Debug)]
struct FaderTouch {
    ch: usize,
    start_fy: f32,
    start_val: f32,
    t0: f32,
    armed: bool,
    dead: bool,
}

/// How long a finger must rest on a fader (touch-arm) before it moves a level, and how far it may stray meanwhile.
pub const ARM_SECS: f32 = 0.25;
pub const ARM_SLOP: f32 = 0.06;
pub const NAME_MAX: usize = 10;
/// The show name and the episode title may be longer than a channel name.
pub const TITLE_MAX: usize = 24;

impl PodcastApp {
    pub fn new(modbus: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>) -> Self {
        let root = crate::apps::sd_browser::sd_root().join("exports").join("podcast");
        let pads = crate::apps::sd_browser::sd_root().join("podcast").join("pads");
        Self::build(modbus, bus, mixer, root, Some(pads))
    }

    /// `root`: where takes go. `pads`: the folder of replacement pad sounds, if any.
    pub fn build(modbus: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>, root: PathBuf, pads: Option<PathBuf>) -> Self {
        let output = bus.register(APP_NAME);
        let mm = bus.register(MM_NAME);
        let mix = mixer.register(APP_NAME, &modbus);
        let sh = Arc::new(Shared::new(output, mm, mix));
        let mut bank = pads::factory();
        if let Some(p) = pads.as_ref() {
            pads::load_user(&mut bank, p);
        }
        if let Ok(mut b) = sh.bank.lock() {
            *b = Arc::new(bank);
        }
        sh.bank_gen.fetch_add(1, Relaxed);
        let proc: Box<dyn AudioProcessor> = Box::new(Processor { p: Proc::new(Arc::clone(&sh), 48_000.0) });
        let own = [bus.index_of(APP_NAME).unwrap_or(NO_SOURCE), bus.index_of(MM_NAME).unwrap_or(NO_SOURCE)];
        let mut a = PodcastApp {
            sh,
            bus,
            proc: Some(proc),
            core: WideCore::new(),
            slide: None,
            at: 0,
            bank: 0,
            sel_pad: 0,
            sel_ch: 0,
            status: String::new(),
            status_age: 0.0,
            secs: 0.0,
            ticks: 0,
            srcs: vec!["none".to_string(); N_SRC],
            src_touched: false,
            recorder: None,
            markers: Vec::new(),
            marker_names: Vec::new(),
            armed: 0.0,
            last: None,
            take_no: 1,
            left_min: 0,
            free: 0,
            low_warned: false,
            free_override: None,
            live_stems: 0,
            root,
            show_name: "show".to_string(),
            busy: Arc::new(AtomicBool::new(false)),
            job: Arc::new(Mutex::new(None)),
            prev_pad: [false; 16],
            wide_tap: None,
            own,
            kb: None,
            kb_buf: String::new(),
            ft: None,
            last_fader_tap: None,
            fine_held: false,
            focus: Focus::Level,
            ride: Ride::new(),
            motor: Motor::OFF,
            episode: String::new(),
            mp3_prog: Arc::new(mp3::Progress::default()),
            mp3_busy: Arc::new(AtomicBool::new(false)),
            mp3_job: Arc::new(Mutex::new(None)),
        };
        a.take_no = a.next_take_no();
        a.refresh_left();
        a
    }

    pub fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.sh)
    }

    pub(crate) fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0.0;
    }

    fn next_take_no(&self) -> usize {
        let d = record::next_take_dir(&self.root, &self.show_name);
        d.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("take-")).and_then(|n| n.parse().ok()).unwrap_or(1)
    }

    /// Builds the RNNoise state of every channel that has the engine selected and none yet, on a worker thread (building
    /// one takes about 10 ms, which the audio thread must never spend). The audio thread takes the finished box at the
    /// start of its next block; until then the channel hears the classic engine (`Cleaner`). Called every tick, and so
    /// at app open for channels saved with RNNoise, and a block or two after the engine button is pressed.
    pub(crate) fn prepare_rnn(&mut self) {
        let rate = self.sh.rate.load(Relaxed).max(8000) as f32;
        for ch in 0..N_CH {
            if self.sh.pick(cp(ch, C_ENGINE)) != 1 {
                continue;
            }
            if self.sh.rnn_stage[ch].compare_exchange(engine::RNN_NONE, engine::RNN_BUILDING, Relaxed, Relaxed).is_err() {
                continue;
            }
            let sh = Arc::clone(&self.sh);
            let spawned = std::thread::Builder::new().name("podcast-rnn".into()).spawn(move || {
                let p = clean::PreparedRnn::build(rate);
                if let Ok(mut slot) = sh.rnn_inbox[ch].lock() {
                    *slot = Some(p);
                }
                let _ = sh.rnn_stage[ch].compare_exchange(engine::RNN_BUILDING, engine::RNN_DELIVERED, Relaxed, Relaxed);
            });
            if spawned.is_err() {
                self.sh.rnn_stage[ch].store(engine::RNN_NONE, Relaxed);
            }
        }
    }

    fn refresh_left(&mut self) {
        self.free = self.free_override.as_ref().map(|a| a.load(Relaxed)).unwrap_or_else(|| record::free_bytes(&self.root));
        let fmt = self.recorder.as_ref().map(|r| r.format()).unwrap_or_else(|| self.sh.rec_format());
        self.left_min = record::minutes_left_fmt(self.free, &fmt, self.live_stems.max(self.planned_stems()));
        if self.recording() && self.left_min < 10 && !self.low_warned {
            self.low_warned = true;
            self.say(format!("ONLY {} MIN LEFT ON THE CARD - THE TAKE STOPS BY ITSELF BEFORE IT IS FULL", self.left_min));
        }
    }

    /// What the recorder is given besides the format: the tests' card, when there is one.
    fn rec_opts(&self) -> record::Opts {
        let space: Option<Arc<dyn Fn() -> u64 + Send + Sync>> = self.free_override.as_ref().map(|a| {
            let a = Arc::clone(a);
            Arc::new(move || a.load(Relaxed)) as Arc<dyn Fn() -> u64 + Send + Sync>
        });
        record::Opts { space, quota: None }
    }

    fn planned_stems(&self) -> usize {
        1 + (0..N_SRC).filter(|c| self.sh.src[*c].load(Relaxed) != NO_SOURCE).count()
    }

    // ---- sources
    pub(crate) fn src_step(&mut self, ch: usize, step: i32) {
        if ch >= N_SRC {
            return;
        }
        let mut cur = self.sh.src[ch].load(Relaxed);
        for _ in 0..8 {
            cur = self.bus.cycle(cur, step);
            if !self.own.contains(&cur) || cur == NO_SOURCE {
                break;
            }
        }
        self.sh.src[ch].store(cur, Relaxed);
        self.src_touched = true;
        self.wake_sources();
        self.srcs[ch] = self.bus.source_name(cur);
    }

    /// Reads the bus buffers the channels listen to (and so wakes those apps), and hands them to the audio thread.
    fn wake_sources(&mut self) {
        for ch in 0..N_SRC {
            let idx = self.sh.src[ch].load(Relaxed);
            let want = if idx == NO_SOURCE || self.own.contains(&idx) { None } else { self.bus.get(idx) };
            if let Ok(mut slot) = self.sh.inputs[ch].lock() {
                let same = match (slot.as_ref(), want.as_ref()) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                };
                if !same {
                    *slot = want;
                }
            }
        }
        if !self.src_touched && self.sh.src[0].load(Relaxed) == NO_SOURCE {
            if let Some(i) = self.bus.index_of("Hardware input") {
                self.sh.src[0].store(i, Relaxed);
            }
        }
    }

    fn refresh_names(&mut self) {
        for ch in 0..N_SRC {
            self.srcs[ch] = self.bus.source_name(self.sh.src[ch].load(Relaxed));
        }
    }

    // ---- recording
    pub(crate) fn recording(&self) -> bool {
        self.recorder.is_some()
    }

    /// REC: starts a take. While one runs the first press arms the stop and the second (within 3 s) ends it.
    pub(crate) fn rec_press(&mut self) {
        if !self.recording() {
            self.start_take();
        } else if self.armed > 0.0 {
            self.stop_take();
        } else {
            self.armed = 3.0;
            self.say("PRESS AGAIN TO STOP AND SAVE");
        }
    }

    pub(crate) fn start_take(&mut self) {
        if self.recording() {
            return;
        }
        let rate = self.sh.rate.load(Relaxed).max(8000);
        let mut live = [false; 7];
        for (c, l) in live.iter_mut().enumerate().take(N_SRC) {
            *l = self.sh.src[c].load(Relaxed) != NO_SOURCE;
        }
        live[CH_PADS] = true;
        self.live_stems = live.iter().filter(|x| **x).count();
        let dir = record::next_take_dir(&self.root, &self.show_name);
        let names: Vec<String> = (0..N_CH).map(|c| self.sh.ch_name(c)).collect();
        let lat = engine::path_latency(rate as f32);
        let fmt = self.sh.rec_format();
        self.low_warned = false;
        match Recorder::start_fmt(&dir, rate, &fmt, live, &names, lat.stem, lat.master, self.rec_opts()) {
            Some(r) => {
                if let Ok(mut g) = self.sh.rec_ring.lock() {
                    *g = Some(Arc::clone(&r.ring));
                }
                self.sh.rec_gen.fetch_add(1, Relaxed);
                self.sh.rec_frames.store(0, Relaxed);
                self.sh.rec_pause.store(false, Relaxed);
                self.sh.reset_loudness();
                self.sh.rec_on.store(true, Relaxed);
                self.recorder = Some(r);
                self.markers.clear();
                self.marker_names.clear();
                self.take_no = self.next_take_no();
                self.say(format!("RECORDING TAKE {:03}", self.take_no));
            }
            None => self.say("CANNOT WRITE TO THE CARD"),
        }
    }

    pub(crate) fn stop_take(&mut self) {
        let Some(r) = self.recorder.take() else { return };
        self.sh.rec_on.store(false, Relaxed);
        self.sh.rec_pause.store(false, Relaxed);
        self.armed = 0.0;
        let info = r.finish(&self.markers, &self.marker_names);
        if let Ok(mut g) = self.sh.rec_ring.lock() {
            *g = None;
        }
        self.sh.rec_gen.fetch_add(1, Relaxed);
        let secs = info.frames as f32 / info.rate.max(1) as f32;
        let (wave, measure) = match show::waveform(&info.dir, 700) {
            Some((w, _, m)) => (w, Some(m)),
            None => (Vec::new(), None),
        };
        let name = info.dir.file_name().and_then(|n| n.to_str()).unwrap_or("take").to_string();
        self.last = Some(LastTake { dir: info.dir.clone(), name: name.clone(), secs, wave, markers: info.markers.clone(), measure, after: None, final_secs: 0.0, format: info.format.short() });
        self.take_no = self.next_take_no();
        let d = if info.dropped > 0 { format!("  {} FRAMES DROPPED", info.dropped) } else { String::new() };
        if info.full {
            self.say(format!("CARD FULL - {} SAVED AND CLOSED AT {}, THE FILES ARE COMPLETE", name.to_uppercase(), record::clock(secs as f64)));
        } else {
            self.say(format!("SAVED {} {}{}", name.to_uppercase(), record::clock(secs as f64), d));
        }
        self.refresh_left();
    }

    pub(crate) fn pause(&mut self) {
        if !self.recording() {
            self.say("NOT RECORDING");
            return;
        }
        let p = !self.sh.rec_pause.load(Relaxed);
        self.sh.rec_pause.store(p, Relaxed);
        self.say(if p { "PAUSED" } else { "RECORDING" });
    }

    pub(crate) fn mark(&mut self) {
        if !self.recording() {
            self.say("START A TAKE TO DROP MARKERS");
            return;
        }
        let t = self.sh.recording_secs();
        self.markers.push(t);
        self.say(format!("MARKER {} AT {}", self.markers.len(), record::clock(t)));
    }

    #[cfg(test)]
    pub(crate) fn busy_for_test(&self) -> bool {
        self.busy.load(Relaxed)
    }

    #[cfg(test)]
    pub(crate) fn poll_job_for_test(&mut self) {
        self.poll_job();
    }

    pub(crate) fn run_master(&mut self) {
        if self.busy.load(Relaxed) {
            return;
        }
        let Some(last) = self.last.as_ref() else {
            self.say("RECORD A TAKE FIRST");
            return;
        };
        let dir = last.dir.clone();
        let target = TARGETS[self.sh.pick(G_TARGET).min(3)];
        let ceil = self.sh.p(G_CEIL);
        let trim = self.sh.on(G_TRIM).then(|| (self.sh.p(G_HEAD), self.sh.p(G_TAIL)));
        self.busy.store(true, Relaxed);
        let (busy, job) = (Arc::clone(&self.busy), Arc::clone(&self.job));
        self.say("MASTERING...");
        let spawned = std::thread::Builder::new().name("podcast-master".into()).spawn(move || {
            let r = show::finalise(&dir, target, ceil, trim);
            if let Ok(mut j) = job.lock() {
                *j = Some(r);
            }
            busy.store(false, Relaxed);
        });
        if spawned.is_err() {
            self.busy.store(false, Relaxed);
            self.say("COULD NOT START");
        }
    }

    fn poll_job(&mut self) {
        let r = self.job.lock().ok().and_then(|mut j| j.take());
        match r {
            Some(Ok((before, after, secs))) => {
                if let Some(l) = self.last.as_mut() {
                    l.after = Some(after);
                    l.final_secs = secs;
                }
                self.say(format!("MASTERED {} TO {} LUFS", show::db_str(before.integrated), show::db_str(after.integrated)));
            }
            Some(Err(e)) => self.say(e),
            None => {}
        }
    }

    /// EXPORT MP3: the master (and the loudness-matched master, and the stems when asked) of the last take, on a worker
    /// thread, with the bar on SHOW. Pressed again while it runs it cancels.
    pub(crate) fn export_mp3(&mut self) {
        if self.mp3_busy.load(Relaxed) {
            self.mp3_prog.cancel.store(true, Relaxed);
            self.say("CANCELLING THE MP3 EXPORT...");
            return;
        }
        if self.recording() {
            self.say("STOP THE TAKE FIRST");
            return;
        }
        let Some(last) = self.last.as_ref() else {
            self.say("RECORD A TAKE FIRST");
            return;
        };
        let dir = last.dir.clone();
        let n: u32 = last.name.strip_prefix("take-").and_then(|s| s.parse().ok()).unwrap_or(1);
        let q = mp3::Quality::from_index(self.sh.pick(G_MP3_RATE));
        let stems = self.sh.on(G_MP3_STEMS);
        let show_name = self.show_name.clone();
        let episode = if self.episode.trim().is_empty() { format!("{show_name} take {n:03}") } else { self.episode.clone() };
        self.mp3_busy.store(true, Relaxed);
        self.mp3_prog.reset();
        let (busy, job, prog) = (Arc::clone(&self.mp3_busy), Arc::clone(&self.mp3_job), Arc::clone(&self.mp3_prog));
        let used = mp3::fit_quality(q, 2, last.secs.max(last.final_secs) / 60.0, mp3::MEMORY_BUDGET_MB);
        match mp3::fallback_note(q, used) {
            Some(n) => self.say(format!("MP3: {n}")),
            None => self.say(format!("MP3 {}...", q.label())),
        }
        let spawned = std::thread::Builder::new().name("podcast-mp3".into()).spawn(move || {
            let r = mp3::export_take(&dir, q, stems, &show_name, &episode, Some(n), &prog);
            if let Ok(mut j) = job.lock() {
                *j = Some(r);
            }
            busy.store(false, Relaxed);
        });
        if spawned.is_err() {
            self.mp3_busy.store(false, Relaxed);
            self.say("COULD NOT START");
        }
    }

    fn poll_mp3(&mut self) {
        let r = self.mp3_job.lock().ok().and_then(|mut j| j.take());
        match r {
            Some(Ok(v)) => {
                let mb = v.iter().map(|e| e.bytes).sum::<u64>() as f32 / 1.0e6;
                let fell = self.mp3_prog.fell_back.load(Relaxed);
                let note = if fell > 0 { format!(" ({fell} KBPS TOO LONG FOR RAM - USED 320)") } else { String::new() };
                self.say(format!("MP3 DONE: {} FILES, {mb:.1} MB, IN THE TAKE FOLDER{note}", v.len()));
            }
            Some(Err(e)) => self.say(if e == "CANCELLED" { "MP3 EXPORT CANCELLED".to_string() } else { format!("MP3 FAILED: {e}") }),
            None => {}
        }
    }

    pub(crate) fn export_chapters(&mut self) {
        if self.recording() {
            self.say("STOP THE TAKE FIRST");
            return;
        }
        let Some(l) = self.last.as_ref() else {
            self.say("RECORD A TAKE FIRST");
            return;
        };
        let ok = record::write_sidecars(&l.dir, &l.markers, &[]).is_ok();
        let d = l.dir.join("chapters.txt");
        self.say(if ok { format!("CHAPTERS SAVED {}", d.display()).to_uppercase() } else { "COULD NOT WRITE CHAPTERS".to_string() });
    }

    pub(crate) fn clear_marks(&mut self) {
        if self.recording() {
            let n = self.markers.len();
            self.markers.clear();
            self.say(format!("{n} MARKERS CLEARED"));
        } else {
            self.say("MARKERS CAN BE CLEARED WHILE RECORDING");
        }
    }

    pub(crate) fn reload_pads(&mut self) {
        let mut bank = pads::factory();
        let n = pads::load_user(&mut bank, &crate::apps::sd_browser::sd_root().join("podcast").join("pads"));
        if let Ok(mut b) = self.sh.bank.lock() {
            *b = Arc::new(bank);
        }
        self.sh.bank_gen.fetch_add(1, Relaxed);
        self.say(format!("PADS RELOADED  {n} FROM THE CARD"));
    }

    // ---- the wide canvas
    pub(crate) fn model(&self) -> Model<'_> {
        Model {
            sh: &self.sh,
            bank: self.bank,
            sel_pad: self.sel_pad,
            sel_ch: self.sel_ch,
            status: &self.status,
            srcs: &self.srcs,
            armed: self.armed > 0.0,
            markers: self.markers.len(),
            last: self.last.as_ref(),
            left_min: self.left_min,
            busy: self.busy.load(Relaxed),
            take_no: self.take_no,
            kb: self.kb.map(|k| (k, self.kb_buf.as_str())),
            armed_fader: self.ft.filter(|f| f.armed).map(|f| f.ch),
            show_name: &self.show_name,
            episode: &self.episode,
            mp3_busy: self.mp3_busy.load(Relaxed),
            mp3_frac: self.mp3_prog.fraction(),
            mp3_fell: self.mp3_prog.fell_back.load(Relaxed),
            rec_fmt: self.recorder.as_ref().map(|r| r.format()).unwrap_or_else(|| self.sh.rec_format()),
            rec_stems: self.planned_stems(),
            rec_free: self.free,
            engine_rate: self.sh.rate.load(Relaxed).max(8000),
            focus_label: self.focus_label(),
        }
    }

    /// What the platter is on, for the hint on MIX.
    pub(crate) fn focus_label(&self) -> String {
        match self.focus_target() {
            Some((t, name)) => format!("{name}  {}", show(t.id, self.sh.p(t.id))),
            None => String::new(),
        }
    }

    /// The control the platter rides: its parameter, range, turn and detent, with a name for the picture.
    pub(crate) fn focus_target(&self) -> Option<(Target, String)> {
        let ratio = self.sh.p(G_FADER_RATIO);
        match self.focus {
            Focus::Level => {
                let c = self.sel_ch.min(N_CH);
                let (id, min, max, name) = if c >= N_CH { (G_MASTER, -24.0, 6.0, "MASTER".to_string()) } else { (cp(c, C_LEVEL), -60.0, 12.0, self.sh.ch_name(c).to_uppercase()) };
                Some((Target { id, min, max, per_turn: ride::DB_PER_TURN_FULL * ratio, detent: Some(0.0) }, format!("{name} LEVEL")))
            }
            Focus::Ctl(id) => {
                let d = &defs()[id];
                match d.unit {
                    Unit::Bool | Unit::Pick(_) => None,
                    _ => Some((Target { id, min: d.min, max: d.max, per_turn: (d.max - d.min) * ratio, detent: None }, label_of(id).to_uppercase())),
                }
            }
        }
    }

    /// The platter, once a frame: turns the focused control by how far it turned, with a slew, and asks the motor for
    /// the detent and the walls.
    pub(crate) fn ride_platter(&mut self, r: &Reading, fine: bool) {
        let Some((t, _)) = self.focus_target() else {
            self.motor = Motor::OFF;
            return;
        };
        let cur = self.sh.p(t.id);
        if let Some(v) = self.ride.step(r, &t, cur, fine, 1.0 / 60.0) {
            self.sh.set(t.id, v);
        }
        self.motor = self.ride.motor(r, &t, fine);
    }

    pub(crate) fn wide_ws(&self) -> Vec<crate::ui_kit::wide_kit::Wd<Act>> {
        wide::build(&self.model())
    }

    pub(crate) fn paint_wide(&mut self, view_x: i32) -> Vec<u8> {
        let ws = self.wide_ws();
        let names: Vec<String> = (0..N_CH).map(|c| self.sh.ch_name(c)).collect();
        let pc = Paint { sh: &self.sh, sel_ch: self.sel_ch.min(N_CH), last: self.last.as_ref(), secs: self.secs, armed: self.ft.filter(|f| f.armed).map(|f| f.ch), lock: self.sh.on(G_FADER_LOCK), names: &names, mp3: self.mp3_busy.load(Relaxed).then(|| self.mp3_prog.fraction()) };
        self.core.paint(&ws, view_x, &mut |c, r, id| wide::paint_custom(c, r, id, &pc))
    }

    pub(crate) fn pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        let ws = self.wide_ws();
        let (hit, out) = self.core.pointer_at(&ws, x, y, view_x);
        self.apply_wide(out);
        hit
    }

    pub(crate) fn do_act(&mut self, a: Act) {
        match a {
            Act::Rec => self.rec_press(),
            Act::Pause => self.pause(),
            Act::Mark => self.mark(),
            Act::Bank(b) => self.bank = b.min(pads::BANKS - 1),
            Act::Pad(i) => {
                self.sel_pad = i;
                self.sh.pad_press(i);
                // a touch has no key-up: a HOLD pad plays through its sound, like a one-shot
                if self.sh.pad_mode[i].load(Relaxed) == pads::M_HOLD {
                    self.sh.pad_release(i);
                }
            }
            Act::PadMode => {
                let i = self.sel_pad.min(pads::N_PADS - 1);
                let m = (self.sh.pad_mode[i].load(Relaxed) + 1) % 4;
                self.sh.pad_mode[i].store(m, Relaxed);
                self.say(format!("{} {}", pads::pad_name(i), pads::MODE_NAMES[m as usize]));
            }
            Act::PadStop => self.sh.pad_stop.store(true, Relaxed),
            Act::Toggle(id) => {
                let v = if self.sh.on(id) { 0.0 } else { 1.0 };
                self.sh.set(id, v);
            }
            Act::Choice(id, k) => self.sh.set(id, k as f32),
            Act::RecPreset(k) => {
                if k < 3 {
                    self.sh.set_rec_format(&record::RecFormat::preset(k));
                    self.say(format!("RECORD QUALITY {}: {}", record::PRESET_NAMES[k], record::RecFormat::preset(k).label()));
                } else {
                    self.say("CUSTOM: SET THE DEPTH, THE RATE AND THE STEMS");
                }
                self.refresh_left();
            }
            Act::Src(ch) => self.src_step(ch, 1),
            Act::Chan(c) => {
                self.sel_ch = c.min(N_CH);
                self.focus = Focus::Level;
            }
            Act::Preset(k) => {
                let ch = self.sel_ch.min(N_CH - 1);
                self.sh.apply_preset(ch, k);
                self.say(format!("{} {}", CH_NAMES[ch], PRESET_NAMES[k.min(5)]));
            }
            Act::Ceil => {
                let c = self.sh.p(G_CEIL);
                let n = if c > -0.5 { -1.0 } else if c > -1.5 { -2.0 } else if c > -2.5 { -3.0 } else if c > -3.5 { -6.0 } else { -0.3 };
                self.sh.set(G_CEIL, n);
            }
            Act::Master => self.run_master(),
            Act::Export => self.export_chapters(),
            Act::Mp3 => self.export_mp3(),
            Act::NameShow => {
                self.kb_buf = self.show_name.clone();
                self.kb = Some(Kb::Show);
            }
            Act::NameEpisode => {
                self.kb_buf = self.episode.clone();
                self.kb = Some(Kb::Episode);
            }
            Act::ClearMarks => self.clear_marks(),
            Act::Reload => self.reload_pads(),
            Act::NameChan => {
                let c = self.sel_ch.min(N_CH - 1);
                self.kb_buf = self.sh.ch_name(c);
                self.kb = Some(Kb::Chan(c));
            }
            Act::NamePad => {
                self.kb_buf = self.sh.pad_name(self.sel_pad);
                self.kb = Some(Kb::Pad(self.sel_pad));
            }
            Act::Learn => {
                let c = self.sel_ch.min(N_CH - 1);
                self.sh.learn[c].store(true, Relaxed);
                self.say(format!("LEARNING {} - STAY QUIET FOR 4 SECONDS", self.sh.ch_name(c).to_uppercase()));
            }
            Act::Forget => {
                let c = self.sel_ch.min(N_CH - 1);
                self.sh.forget[c].store(true, Relaxed);
                self.say("ROOM TONE FORGOTTEN");
            }
            Act::Key(c) => {
                if self.kb_buf.chars().count() < self.kb_max() {
                    self.kb_buf.push(c);
                }
            }
            Act::KeySpace => {
                if self.kb_buf.chars().count() < self.kb_max() {
                    self.kb_buf.push(' ');
                }
            }
            Act::KeyBack => {
                self.kb_buf.pop();
            }
            Act::KeyCancel => self.kb = None,
            Act::KeyDone => {
                let n = self.kb_buf.trim().to_string();
                if !n.is_empty() {
                    match self.kb {
                        Some(Kb::Chan(c)) => {
                            if let Ok(mut v) = self.sh.ch_names.lock() {
                                v[c] = n;
                            }
                        }
                        Some(Kb::Pad(i)) => {
                            if let Ok(mut v) = self.sh.pad_names.lock() {
                                v[i] = n;
                            }
                        }
                        Some(Kb::Show) => {
                            self.show_name = n;
                            self.take_no = self.next_take_no();
                        }
                        Some(Kb::Episode) => self.episode = n,
                        None => {}
                    }
                } else if self.kb == Some(Kb::Episode) {
                    // an empty episode title is allowed: the tag then says "<show> take NNN"
                    self.episode.clear();
                }
                self.kb = None;
            }
        }
    }

    fn kb_max(&self) -> usize {
        match self.kb {
            Some(Kb::Show) | Some(Kb::Episode) => TITLE_MAX,
            _ => NAME_MAX,
        }
    }

    fn apply_wide(&mut self, out: Out<Act>) {
        match out {
            Out::None => {}
            Out::Act(a) => self.do_act(a),
            Out::Set { id, t, idx, first } => {
                let again = first && self.wide_tap.map(|(p, at)| p == id && self.secs - at < 0.45).unwrap_or(false);
                if first {
                    self.wide_tap = Some((id, self.secs));
                }
                if again {
                    self.sh.reset(id);
                    self.wide_tap = None;
                } else {
                    // a press only selects: writing the reported value back would snap it to the slider's grid
                    if !first {
                        let res = wide::res_of(id);
                        let v = if idx >= 0 && res > 1 { idx as f32 / (res - 1) as f32 } else { t };
                        self.sh.set_n(id, v);
                    }
                    if !matches!(defs()[id].unit, Unit::Bool | Unit::Pick(_)) {
                        self.focus = Focus::Ctl(id);
                    }
                }
            }
            Out::Touch { id, fy, phase, .. } => self.fader_touch(id, fy, phase),
        }
    }

    /// The parameter a fader moves, its travel in dB and its unity value.
    fn fader_target(id: usize) -> Option<(usize, f32, f32)> {
        let ch = id.checked_sub(wide::C_FADER)?;
        match ch {
            c if c < N_CH => Some((cp(c, C_LEVEL), 72.0, 0.0)),
            N_CH => Some((G_MASTER, 30.0, 0.0)),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn fader_target_for_test(id: usize) -> Option<(usize, f32, f32)> {
        Self::fader_target(id)
    }

    pub(crate) fn fader_touch(&mut self, id: usize, fy: f32, phase: Phase) {
        let Some((param, range, unity)) = Self::fader_target(id) else { return };
        let ch = id - wide::C_FADER;
        let lock = self.sh.on(G_FADER_LOCK);
        match phase {
            Phase::Down => {
                // two touches within 0.45 s on the same fader: back to unity
                if self.last_fader_tap.map(|(c, t)| c == ch && self.secs - t < 0.45).unwrap_or(false) {
                    self.sh.set(param, unity);
                    self.last_fader_tap = None;
                    self.ft = Some(FaderTouch { ch, start_fy: fy, start_val: unity, t0: self.secs, armed: false, dead: true });
                    self.say(format!("{} BACK TO 0 dB", if ch == N_CH { "MASTER".to_string() } else { self.sh.ch_name(ch).to_uppercase() }));
                } else {
                    self.last_fader_tap = Some((ch, self.secs));
                    self.ft = Some(FaderTouch { ch, start_fy: fy, start_val: self.sh.p(param), t0: self.secs, armed: !lock, dead: false });
                }
                self.sel_ch = ch;
                self.focus = Focus::Level;
            }
            Phase::Move => {
                let Some(mut f) = self.ft else { return };
                if f.dead || f.ch != ch {
                    return;
                }
                if !f.armed {
                    if (fy - f.start_fy).abs() > ARM_SLOP {
                        f.dead = true; // moved before it was armed: an accidental swipe, ignore the whole touch
                    } else if self.secs - f.t0 >= ARM_SECS {
                        f.armed = true;
                        f.start_fy = fy;
                        f.start_val = self.sh.p(param);
                    }
                    self.ft = Some(f);
                    return;
                }
                let ratio = self.sh.p(G_FADER_RATIO) * if self.fine_held { 0.2 } else { 1.0 };
                self.sh.set(param, f.start_val - (fy - f.start_fy) * range * ratio);
                self.last_fader_tap = None;
            }
            Phase::Up => {
                if let Some(f) = self.ft {
                    // a touch that moved the level is not the first half of a double tap
                    if f.armed && (self.sh.p(param) - f.start_val).abs() > 0.05 {
                        self.last_fader_tap = None;
                    }
                }
                self.ft = None;
            }
        }
    }

    pub(crate) fn tick_input(&mut self, input: &Input) {
        let l1 = input.shoulders[0];
        self.fine_held = l1;
        if self.kb.is_some() {
            self.prev_pad = input.grid;
            self.motor = Motor::OFF;
            return;
        }
        self.ride_platter(&input.platter, l1);
        for k in 0..16 {
            let down = input.grid[k];
            let edge = down && !self.prev_pad[k];
            let up = !down && self.prev_pad[k];
            if k < 8 {
                let pad = self.bank * pads::PER_BANK + k;
                if edge {
                    self.sel_pad = pad;
                    self.sh.pad_press(pad);
                } else if up {
                    self.sh.pad_release(pad);
                }
            } else if edge {
                match k {
                    8..=11 => self.bank = k - 8,
                    12 => self.mark(),
                    13 => self.pause(),
                    14 => self.rec_press(),
                    _ => self.sh.pad_stop.store(true, Relaxed),
                }
            }
        }
        self.prev_pad = input.grid;
        if input.shoulder_press[1] {
            self.core.next_panel(&wide::SPEC, true);
        }
        if input.navigation_steps != 0 {
            self.core.want_hop(input.navigation_steps);
        }
        if input.knob2 != 0 {
            self.sel_ch = (self.sel_ch as i32 + input.knob2.signum()).clamp(0, N_CH as i32) as usize;
            self.focus = Focus::Level;
        }
        if input.knob1 != 0 {
            let step = if l1 { 3.0 } else { 0.5 } * input.knob1 as f32;
            let (id, lo) = if self.sel_ch >= N_CH { (G_MASTER, -24.0) } else { (cp(self.sel_ch, C_LEVEL), -60.0) };
            let _ = lo;
            self.sh.set(id, self.sh.p(id) + step);
        }
        if input.nav_x != 0 {
            let (id, _) = if self.sel_ch >= N_CH { (G_MASTER, 0) } else { (cp(self.sel_ch, C_LEVEL), 0) };
            self.sh.set(id, self.sh.p(id) + 0.5 * input.nav_x.signum() as f32);
        }
        if input.knob1_press {
            self.rec_press();
        }
        if input.knob2_press {
            self.mark();
        }
    }
}

impl App for PodcastApp {
    fn instance_params(&self) -> Vec<Param> {
        let mut v: Vec<Param> = (0..N_PARAMS).map(|i| Param { label: label_of(i), value: show(i, self.sh.p(i)), norm: Some(self.sh.n(i)) }).collect();
        for ch in 0..N_SRC {
            let name = self.bus.source_name(self.sh.src[ch].load(Relaxed));
            v.push(Param { label: format!("{} Source", CH_NAMES[ch]), value: name, norm: None });
        }
        for i in 0..pads::N_PADS {
            let m = self.sh.pad_mode[i].load(Relaxed) as usize;
            v.push(Param { label: format!("Pad {} Mode", pads::pad_file(i).trim_end_matches(".wav")), value: pads::MODE_NAMES[m.min(3)].to_string(), norm: Some(m as f32 / 3.0) });
        }
        for c in 0..N_CH {
            v.push(Param { label: format!("Name {}", CH_NAMES[c]), value: self.sh.ch_name(c), norm: None });
        }
        for i in 0..pads::N_PADS {
            if self.sh.pad_name(i) != pads::pad_name(i) {
                v.push(Param { label: format!("Pad {} Name", pads::pad_file(i).trim_end_matches(".wav")), value: self.sh.pad_name(i), norm: None });
            }
        }
        v.push(Param { label: "Show Name".to_string(), value: self.show_name.clone(), norm: None });
        v.push(Param { label: "Episode Title".to_string(), value: self.episode.clone(), norm: None });
        v.extend(self.core.pan_params());
        v
    }

    fn restore_params(&mut self, saved: &[Param]) {
        for i in 0..N_PARAMS {
            let l = label_of(i);
            if let Some(p) = saved.iter().find(|p| p.label == l) {
                if let Some(n) = p.norm {
                    self.sh.set_n(i, n);
                } else if let Some(v) = from_text(i, &p.value) {
                    self.sh.set(i, v);
                }
            }
        }
        for ch in 0..N_SRC {
            let l = format!("{} Source", CH_NAMES[ch]);
            if let Some(p) = saved.iter().find(|p| p.label == l) {
                let idx = self.bus.index_of(&p.value).unwrap_or(NO_SOURCE);
                self.sh.src[ch].store(idx, Relaxed);
                self.src_touched = true;
            }
        }
        for i in 0..pads::N_PADS {
            let l = format!("Pad {} Mode", pads::pad_file(i).trim_end_matches(".wav"));
            if let Some(p) = saved.iter().find(|p| p.label == l) {
                if let Some(m) = pads::MODE_NAMES.iter().position(|n| *n == p.value) {
                    self.sh.pad_mode[i].store(m as u8, Relaxed);
                }
            }
        }
        for c in 0..N_CH {
            if let Some(p) = saved.iter().find(|p| p.label == format!("Name {}", CH_NAMES[c])) {
                if let Ok(mut v) = self.sh.ch_names.lock() {
                    v[c] = p.value.chars().take(NAME_MAX).collect();
                }
            }
        }
        for i in 0..pads::N_PADS {
            let l = format!("Pad {} Name", pads::pad_file(i).trim_end_matches(".wav"));
            if let Some(p) = saved.iter().find(|p| p.label == l) {
                if let Ok(mut v) = self.sh.pad_names.lock() {
                    v[i] = p.value.chars().take(NAME_MAX).collect();
                }
            }
        }
        if let Some(p) = saved.iter().find(|p| p.label == "Show Name") {
            let n: String = p.value.chars().take(TITLE_MAX).collect();
            if !n.trim().is_empty() {
                self.show_name = n;
                self.take_no = self.next_take_no();
            }
        }
        if let Some(p) = saved.iter().find(|p| p.label == "Episode Title") {
            self.episode = p.value.chars().take(TITLE_MAX).collect();
        }
        self.core.pan_restore(saved);
        self.refresh_names();
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut r: Vec<(String, String, bool)> = (G_TARGET..N_PARAMS).map(|i| (label_of(i), show(i, self.sh.p(i)), false)).collect();
        r.extend(self.core.pan.rows().into_iter().map(|(l, v)| (l.to_string(), v, false)));
        r
    }

    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let mut v: Vec<RowShape> = (G_TARGET..N_PARAMS)
            .map(|i| match defs()[i].unit {
                Unit::Bool => RowShape::Toggle(self.sh.on(i)),
                Unit::Pick(l) => RowShape::choice(self.sh.pick(i), l.len()),
                _ => RowShape::Slider(self.sh.n(i)),
            })
            .collect();
        v.extend(self.core.pan_shapes());
        v
    }

    fn adjust_setting(&mut self, index: usize, delta: i32) {
        let n = N_PARAMS - G_TARGET;
        if index < n {
            let i = G_TARGET + index;
            match defs()[i].unit {
                Unit::Bool => self.sh.set(i, if delta != 0 { 1.0 - self.sh.p(i).round() } else { self.sh.p(i) }),
                Unit::Pick(l) => self.sh.set(i, (self.sh.pick(i) as i32 + delta.signum()).clamp(0, l.len() as i32 - 1) as f32),
                _ => self.sh.set_n(i, self.sh.n(i) + delta as f32 * 0.02),
            }
        } else {
            self.core.pan_adjust(index - n, delta);
        }
    }

    fn hint(&self) -> String {
        "KEYS 1-8 PADS - 9-12 BANK - 13 MARK - 14 PAUSE - 15 REC - K1 LEVEL - K2 CHANNEL - PLATTER RIDES THE FADER (L1 FINE) - K1 PRESS REC".to_string()
    }

    /// Podcast keeps the platter: it rides the focused fader or control (ride.rs) and does not pan the view.
    fn platter(&self) -> Option<Motor> {
        Some(self.motor)
    }

    fn play_surface(&self) -> bool {
        true
    }

    fn wants_fullscreen(&self) -> bool {
        true
    }

    /// A take keeps recording when you leave the app.
    fn needs_background_audio(&self) -> bool {
        self.sh.rec_on.load(Relaxed) || self.sh.peak.iter().any(|p| p.get() > 0.001) || self.sh.pad_on.iter().any(|p| p.load(Relaxed))
    }

    fn running(&self) -> Option<bool> {
        Some(self.recording())
    }

    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.recording() { "STOP" } else { "REC" })
    }

    fn toggle_running(&mut self) {
        self.rec_press();
    }

    fn silence(&mut self) {
        self.sh.pad_stop.store(true, Relaxed);
    }

    fn background_tick(&mut self) {
        self.wake_sources();
        self.poll_job();
        self.poll_mp3();
    }

    fn tick(&mut self, input: &Input) {
        self.secs += 1.0 / 60.0;
        self.ticks = self.ticks.wrapping_add(1);
        self.status_age += 1.0 / 60.0;
        if self.status_age > 4.0 && !self.recording() {
            self.status.clear();
        } else if self.status_age > 6.0 {
            self.status.clear();
        }
        if self.armed > 0.0 {
            self.armed -= 1.0 / 60.0;
            if self.armed <= 0.0 {
                self.armed = 0.0;
                if self.status.starts_with("PRESS AGAIN") {
                    self.status.clear();
                }
            }
        }
        self.core.tick();
        if let Some(f) = self.core.take_focus() {
            self.at = f;
            if let Some(s) = self.slide.as_mut() {
                s.goto(f);
            }
        }
        self.wake_sources();
        self.prepare_rnn();
        if self.recorder.as_ref().map(|r| r.full()).unwrap_or(false) {
            self.stop_take();
        }
        if self.ticks % 20 == 0 {
            self.refresh_names();
        }
        if self.ticks % 120 == 0 {
            self.refresh_left();
        }
        self.poll_job();
        self.poll_mp3();
        if self.slide.is_some() {
            let i2 = self.slide_tick(input);
            self.tick_input(&i2);
        } else {
            self.tick_input(input);
        }
    }

    fn draw(&mut self, fb: &mut crate::display::FrameBuffer) {
        use crate::display::{HEIGHT, WIDTH};
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        let at = self.at;
        let Some(e) = crate::ui_kit::pan::rest_picture(self, at) else { return };
        let (w, h) = (e.width as i32, e.height as i32);
        let px = (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| (x, y))).map(|(x, y)| {
            let (sx, sy) = (x * w / WIDTH as i32, y * h / HEIGHT as i32);
            let i = ((sy * w + sx) * 4) as usize;
            Pixel(Point::new(x, y), Rgb565::new(e.frame_rgba[i] >> 3, e.frame_rgba[i + 1] >> 2, e.frame_rgba[i + 2] >> 3))
        });
        let _ = fb.draw_iter(px);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if let Some(f) = self.core.take_focus() {
            self.at = f;
        }
        let at = self.at;
        match crate::ui_kit::pan::rest_picture(self, at) {
            Some(e) => SlintExtra::Screen(e),
            None => SlintExtra::None,
        }
    }

    fn wide_modal(&self) -> bool {
        self.kb.is_some() || self.slide.is_some()
    }

    /// The slide draws its own position bar; the platter stays the desk's.
    fn wide_own_bar(&self) -> bool {
        self.slide.is_some()
    }

    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        Some(if self.slide.is_some() { &slide::SPEC } else { &wide::SPEC })
    }

    fn paint_window(&mut self, view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        if self.slide.is_some() {
            return self.slide_paint();
        }
        self.paint_wide(view_x)
    }

    fn slint_pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        if self.slide.is_some() {
            return self.slide_pointer(x, y);
        }
        self.pointer_wide(x, y, view_x)
    }

    fn focus_panel(&mut self) -> Option<usize> {
        if self.slide.is_some() {
            return None;
        }
        self.core.take_focus()
    }

    fn take_panel_hop(&mut self) -> i32 {
        if self.slide.is_some() {
            self.core.take_hop();
            return 0;
        }
        self.core.take_hop()
    }

    fn pan_settings(&self) -> crate::ui_kit::pan::PanSettings {
        self.core.pan
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.proc.take()
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let mut a = PodcastApp::new(ctx.get(), ctx.get(), ctx.get());
    a.slide = Some(slide::PcSlide::new());
    Box::new(a)
}

#[allow(dead_code)]
fn _unused(_: ScreenExtra) {}
