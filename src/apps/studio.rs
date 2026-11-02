//! Studio: the device's multitrack. Eight tracks, each fed by any app that
//! makes sound (through the audio bus, the way Clouds taps Plaits), all
//! recorded at once against one clock, looped, mixed and exported.
//!
//! It is the hub the rest of the device plugs into: every app's output is a
//! track source, the Mixer arms an app's track with one tap (`StudioLink`),
//! and arming from anywhere builds and wakes the Studio so the take starts
//! from wherever you are. The Studio's own output is a mixer channel like
//! any other app's, so what you layered sits in the mix alongside what is
//! playing live.
//!
//! The loop is `bars` of 4/4 at `bpm`; tracks are that long and overdub in
//! place (punch in at the head, the old take underneath is replaced where
//! you record). Takes live in pre-sized buffers: the audio thread never
//! allocates, and a take that reaches its buffer's end just stops recording.

use crate::app::play_kit::{self as kit, KitConfig, Knob, Layer, PlayHost, PlayKit, Routes};
use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::audio_bus::{cycle_source, AudioBus, NO_SOURCE};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::studio_link::{StudioLink, MAX_TRACKS};
use crate::util::{accelerate, AtomicF32};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const TRACKS: usize = MAX_TRACKS;
const SR: f32 = 48_000.0;
const MIN_BPM: f32 = 40.0;
const MAX_BPM: f32 = 240.0;
const DEFAULT_BPM: f32 = 120.0;
const MIN_BARS: u32 = 1;
const MAX_BARS: u32 = 32;
/// The longest loop a track holds (32 bars at 40 BPM would be longer; the
/// loop is clamped to this).
const MAX_LOOP: usize = 48_000 * 64;
const OVERVIEW: usize = 64;
const NUM_GROUPS: usize = 1 + TRACKS;

struct Track {
    source: AtomicUsize, // audio bus index or NO_SOURCE
    arm: AtomicBool,
    mute: AtomicBool,
    solo: AtomicBool,
    level: AtomicF32,
    pan: AtomicF32,
    /// The take, mono, one sample per loop frame; pre-sized on the UI thread.
    take: Mutex<Vec<f32>>,
    /// How many frames of the take have been recorded (the rest is silence).
    len: AtomicUsize,
    /// Live level of what this track puts out (or records), 0..1.
    peak: AtomicF32,
}

impl Track {
    fn new() -> Self {
        Self {
            source: AtomicUsize::new(NO_SOURCE),
            arm: AtomicBool::new(false),
            mute: AtomicBool::new(false),
            solo: AtomicBool::new(false),
            level: AtomicF32::new(1.0),
            pan: AtomicF32::new(0.0),
            take: Mutex::new(Vec::new()),
            len: AtomicUsize::new(0),
            peak: AtomicF32::new(0.0),
        }
    }
}

struct Shared {
    bpm: AtomicF32,
    bars: AtomicU32,
    click: AtomicBool,
    playing: AtomicBool,
    recording: AtomicBool,
    /// The loop head, in frames.
    head: AtomicUsize,
    /// Frames in the loop right now (follows bpm and bars).
    loop_len: AtomicUsize,
    tracks: [Track; TRACKS],
    master_peak: AtomicF32,
}

impl Shared {
    fn new() -> Self {
        let s = Self {
            bpm: AtomicF32::new(DEFAULT_BPM),
            bars: AtomicU32::new(4),
            click: AtomicBool::new(false),
            playing: AtomicBool::new(false),
            recording: AtomicBool::new(false),
            head: AtomicUsize::new(0),
            loop_len: AtomicUsize::new(0),
            tracks: std::array::from_fn(|_| Track::new()),
            master_peak: AtomicF32::new(0.0),
        };
        s.loop_len.store(s.frames_per_loop(), Ordering::Relaxed);
        s
    }

    fn frames_per_loop(&self) -> usize {
        let bpm = self.bpm.get().clamp(MIN_BPM, MAX_BPM);
        let bars = self.bars.load(Ordering::Relaxed).clamp(MIN_BARS, MAX_BARS) as f32;
        ((bars * 4.0 * 60.0 / bpm) * SR) as usize
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Bpm,
    Bars,
    Click,
    Record,
    Export,
    ClearAll,
    Source(usize),
    Arm(usize),
    Mute(usize),
    Solo(usize),
    Level(usize),
    Pan(usize),
    Clear(usize),
}

#[derive(Clone, Copy)]
enum Row {
    Group(usize),
    Leaf(Selection),
}

pub struct StudioApp {
    s: Arc<Shared>,
    bus: Arc<AudioBus>,
    link: Arc<StudioLink>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    sensitivity: Arc<AtomicF32>,
    nav_speed: Arc<AtomicF32>,
    list: ParamList,
    expanded: [bool; NUM_GROUPS],
    track: usize,
    kit: PlayKit,
    status: String,
    /// Each track's take as 64 peaks, refreshed a few times a second.
    overviews: Vec<Vec<f32>>,
    overview_at: std::time::Instant,
    export: Option<std::thread::JoinHandle<Result<std::path::PathBuf, String>>>,
    prev_pads: [bool; 16],
}

// Play-view controls, most important first.
const C_TRACK: usize = 0;
const C_LEVEL: usize = 1;
const C_PAN: usize = 2;
const C_BPM: usize = 3;
const C_BARS: usize = 4;
const C_ARM: usize = 5;
const C_MUTE: usize = 6;
const C_SOLO: usize = 7;
const C_CLICK: usize = 8;
const C_RECORD: usize = 9;
const NUM_CONTROLS: usize = 10;

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "studio",
        // TRACKS: the bottom two rows pick a track, the top two arm one.
        // MIX: the bottom two rows mute, the top two solo.
        layers: vec![Layer::Native(0, "TRACKS"), Layer::Native(1, "MIX"), Layer::Controls, Layer::Moments],
        hero: vec![[C_LEVEL, C_PAN], [C_BPM, C_BARS]],
        browse: Some(C_TRACK),
        routes: Routes { stick_x: Some(C_PAN), stick_y: Some(C_LEVEL), hand_l: None, hand_r: None },
        throws: Vec::new(),
        midi_to_pads: false,
        own_expression: false,
    }
}

const BG: Rgb565 = Rgb565::new(0, 0, 0);
const INK: Rgb565 = Rgb565::new(31, 63, 31);
const ACCENT: Rgb565 = Rgb565::new(31, 54, 17);
const DIM: Rgb565 = Rgb565::new(14, 28, 14);

impl StudioApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav_speed: Arc<AtomicF32>, modbus: Arc<ModBus>, bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>, link: Arc<StudioLink>) -> Self {
        let (mix_level, ext_mix_level) = mixer_bus.register("Studio", &modbus);
        Self {
            s: Arc::new(Shared::new()),
            bus_out: bus.register("Studio"),
            bus,
            link,
            mix_level,
            ext_mix_level,
            sensitivity,
            nav_speed,
            list: ParamList::new(),
            expanded: [true; NUM_GROUPS],
            track: 0,
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            status: "Pick a source per track, arm, then record".into(),
            overviews: vec![vec![0.0; OVERVIEW]; TRACKS],
            overview_at: std::time::Instant::now(),
            export: None,
            prev_pads: [false; 16],
        }
    }

    fn t(&self, i: usize) -> &Track {
        &self.s.tracks[i.min(TRACKS - 1)]
    }

    fn source_name(&self, i: usize) -> String {
        self.bus.source_name(self.t(i).source.load(Ordering::Relaxed))
    }

    /// Makes room for a whole loop in a track's take (UI thread; never the audio one).
    fn size_take(&self, i: usize) {
        let want = self.s.loop_len.load(Ordering::Relaxed).min(MAX_LOOP);
        if let Ok(mut take) = self.t(i).take.lock() {
            if take.capacity() < want {
                let have = take.len();
                take.reserve(want - have);
            }
        }
    }

    /// bpm or bars changed: the loop is a new length, every take is resized to it.
    fn loop_changed(&mut self) {
        let frames = self.s.frames_per_loop().min(MAX_LOOP);
        self.s.loop_len.store(frames, Ordering::Relaxed);
        for i in 0..TRACKS {
            if let Ok(mut take) = self.t(i).take.lock() {
                take.truncate(frames);
                self.t(i).len.store(self.t(i).len.load(Ordering::Relaxed).min(frames), Ordering::Relaxed);
            }
            if self.t(i).arm.load(Ordering::Relaxed) || self.t(i).len.load(Ordering::Relaxed) > 0 {
                self.size_take(i);
            }
        }
        if self.s.head.load(Ordering::Relaxed) >= frames {
            self.s.head.store(0, Ordering::Relaxed);
        }
    }

    fn set_arm(&mut self, i: usize, on: bool) {
        let name = self.source_name(i);
        let has_source = self.t(i).source.load(Ordering::Relaxed) != NO_SOURCE;
        let on = on && has_source;
        self.t(i).arm.store(on, Ordering::Relaxed);
        if on {
            self.size_take(i);
        }
        if has_source && self.link.is_armed(&name) != on {
            self.link.toggle_arm(&name);
        }
    }

    /// The Mixer (or anything else) armed apps by name: give each a track.
    fn follow_link(&mut self) {
        let armed = self.link.armed();
        // Tracks whose source is no longer armed outside are disarmed.
        for i in 0..TRACKS {
            let src = self.t(i).source.load(Ordering::Relaxed);
            if src != NO_SOURCE {
                let name = self.bus.source_name(src);
                let want = armed.iter().any(|n| *n == name);
                if self.t(i).arm.load(Ordering::Relaxed) != want {
                    self.t(i).arm.store(want, Ordering::Relaxed);
                    if want {
                        self.size_take(i);
                    }
                }
            }
        }
        // Armed names with no track get the first free one.
        for name in armed {
            let Some(idx) = self.bus.index_of(&name) else { continue };
            if (0..TRACKS).any(|i| self.t(i).source.load(Ordering::Relaxed) == idx) {
                continue;
            }
            if let Some(free) = (0..TRACKS).find(|&i| self.t(i).source.load(Ordering::Relaxed) == NO_SOURCE && self.t(i).len.load(Ordering::Relaxed) == 0) {
                self.t(free).source.store(idx, Ordering::Relaxed);
                self.t(free).arm.store(true, Ordering::Relaxed);
                self.size_take(free);
                self.status = format!("Track {} records {name}", free + 1);
            }
        }
        self.link.set_transport(self.s.playing.load(Ordering::Relaxed), self.s.recording.load(Ordering::Relaxed));
    }

    fn set_recording(&mut self, on: bool) {
        if on {
            let any = (0..TRACKS).any(|i| self.t(i).arm.load(Ordering::Relaxed));
            if !any {
                self.status = "Arm a track first (pads 9-16, or ● in the Mixer)".into();
                return;
            }
            for i in 0..TRACKS {
                if self.t(i).arm.load(Ordering::Relaxed) {
                    self.size_take(i);
                }
            }
            self.s.playing.store(true, Ordering::Relaxed);
            self.s.recording.store(true, Ordering::Relaxed);
            self.status = "Recording".into();
        } else {
            self.s.recording.store(false, Ordering::Relaxed);
            self.status = "Take kept; playing".into();
        }
    }

    fn clear_track(&mut self, i: usize) {
        if let Ok(mut take) = self.t(i).take.lock() {
            take.clear();
        }
        self.t(i).len.store(0, Ordering::Relaxed);
        self.overviews[i] = vec![0.0; OVERVIEW];
    }

    fn export(&mut self) {
        if self.export.is_some() {
            self.status = "Already exporting".into();
            return;
        }
        let frames = self.s.loop_len.load(Ordering::Relaxed);
        let mut mix = vec![[0.0f32; 2]; frames];
        let mut any = false;
        let solo = (0..TRACKS).any(|i| self.t(i).solo.load(Ordering::Relaxed));
        for i in 0..TRACKS {
            let t = self.t(i);
            if t.mute.load(Ordering::Relaxed) || (solo && !t.solo.load(Ordering::Relaxed)) {
                continue;
            }
            let (level, pan) = (t.level.get(), t.pan.get());
            let (l, r) = pan_gains(pan);
            if let Ok(take) = t.take.lock() {
                for (k, s) in take.iter().take(frames).enumerate() {
                    mix[k][0] += s * level * l;
                    mix[k][1] += s * level * r;
                    any |= *s != 0.0;
                }
            }
        }
        if !any {
            self.status = "Nothing recorded to export".into();
            return;
        }
        self.status = "Exporting…".into();
        self.export = Some(std::thread::spawn(move || {
            let dir = std::env::var_os("PORTAMAX_MEDIA_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/media"))).join("recordings");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
            let path = dir.join(format!("studio-{stamp}.wav"));
            let spec = hound::WavSpec { channels: 2, sample_rate: SR as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
            let mut w = hound::WavWriter::create(&path, spec).map_err(|e| e.to_string())?;
            for f in &mix {
                for c in f {
                    w.write_sample((c.clamp(-1.0, 1.0) * 32767.0) as i16).map_err(|e| e.to_string())?;
                }
            }
            w.finalize().map_err(|e| e.to_string())?;
            Ok(path)
        }));
    }

    fn poll_export(&mut self) {
        if self.export.as_ref().is_some_and(|h| h.is_finished()) {
            let h = self.export.take().unwrap();
            self.status = match h.join() {
                Ok(Ok(p)) => format!("Saved {}", p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()),
                Ok(Err(e)) => format!("Export failed: {e}"),
                Err(_) => "Export failed".into(),
            };
        }
    }

    fn refresh_overviews(&mut self) {
        if self.overview_at.elapsed() < std::time::Duration::from_millis(250) {
            return;
        }
        self.overview_at = std::time::Instant::now();
        let frames = self.s.loop_len.load(Ordering::Relaxed).max(1);
        for i in 0..TRACKS {
            let len = self.t(i).len.load(Ordering::Relaxed);
            if len == 0 {
                self.overviews[i].iter_mut().for_each(|v| *v = 0.0);
                continue;
            }
            let s = Arc::clone(&self.s);
            let guard = s.tracks[i].take.try_lock();
            if let Ok(take) = guard {
                let mut ov = [0.0f32; OVERVIEW];
                for (k, o) in ov.iter_mut().enumerate() {
                    let (a, b) = (frames * k / OVERVIEW, frames * (k + 1) / OVERVIEW);
                    let b = b.min(take.len()).min(len);
                    *o = if a < b { take[a..b].iter().fold(0.0f32, |m, v| m.max(v.abs())).min(1.0) } else { 0.0 };
                }
                drop(take);
                self.overviews[i].copy_from_slice(&ov);
            }
        }
    }

    fn group_leaves(&self, g: usize) -> Vec<Selection> {
        if g == 0 {
            return vec![Selection::Bpm, Selection::Bars, Selection::Click, Selection::Record, Selection::Export, Selection::ClearAll];
        }
        let i = g - 1;
        vec![Selection::Source(i), Selection::Arm(i), Selection::Mute(i), Selection::Solo(i), Selection::Level(i), Selection::Pan(i), Selection::Clear(i)]
    }

    fn visible_rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for g in 0..NUM_GROUPS {
            rows.push(Row::Group(g));
            if self.expanded[g] {
                rows.extend(self.group_leaves(g).into_iter().map(Row::Leaf));
            }
        }
        rows
    }

    fn group_name(&self, g: usize) -> String {
        if g == 0 { "Session".into() } else { format!("Track {g}") }
    }

    fn group_summary(&self, g: usize) -> String {
        if g == 0 {
            format!("{:.0} BPM \u{B7} {} bars", self.s.bpm.get(), self.s.bars.load(Ordering::Relaxed))
        } else {
            let i = g - 1;
            let t = self.t(i);
            let mut tags = Vec::new();
            if t.arm.load(Ordering::Relaxed) { tags.push("armed"); }
            if t.mute.load(Ordering::Relaxed) { tags.push("mute"); }
            if t.solo.load(Ordering::Relaxed) { tags.push("solo"); }
            if t.len.load(Ordering::Relaxed) > 0 { tags.push("take"); }
            format!("{}{}", self.source_name(i), if tags.is_empty() { String::new() } else { format!(" \u{B7} {}", tags.join(" ")) })
        }
    }

    fn leaf_name(&self, sel: Selection) -> String {
        use Selection::*;
        match sel {
            Bpm => "BPM",
            Bars => "Bars",
            Click => "Click",
            Record => "Record",
            Export => "Export WAV / R1",
            ClearAll => "Clear all / R1",
            Source(_) => "Source",
            Arm(_) => "Arm",
            Mute(_) => "Mute",
            Solo(_) => "Solo",
            Level(_) => "Level",
            Pan(_) => "Pan",
            Clear(_) => "Clear take / R1",
        }
        .into()
    }

    fn leaf_value(&self, sel: Selection) -> String {
        use Selection::*;
        let onoff = |b: bool| if b { "on".to_string() } else { "off".to_string() };
        match sel {
            Bpm => format!("{:.0}", self.s.bpm.get()),
            Bars => self.s.bars.load(Ordering::Relaxed).to_string(),
            Click => onoff(self.s.click.load(Ordering::Relaxed)),
            Record => onoff(self.s.recording.load(Ordering::Relaxed)),
            Export => "stereo mix".into(),
            ClearAll => "every take".into(),
            Source(i) => self.source_name(i),
            Arm(i) => onoff(self.t(i).arm.load(Ordering::Relaxed)),
            Mute(i) => onoff(self.t(i).mute.load(Ordering::Relaxed)),
            Solo(i) => onoff(self.t(i).solo.load(Ordering::Relaxed)),
            Level(i) => format!("{:.0}%", self.t(i).level.get() * 100.0),
            Pan(i) => {
                let p = self.t(i).pan.get();
                if p.abs() < 0.01 { "centre".into() } else if p < 0.0 { format!("L {:.0}", -p * 100.0) } else { format!("R {:.0}", p * 100.0) }
            }
            Clear(i) => format!("{:.1} s", self.t(i).len.load(Ordering::Relaxed) as f32 / SR),
        }
    }

    fn edit(&mut self, sel: Selection, delta: i32) {
        use Selection::*;
        if delta == 0 {
            return;
        }
        let sens = self.sensitivity.get();
        let step = delta.signum();
        match sel {
            Bpm => {
                self.s.bpm.set((self.s.bpm.get() + accelerate(delta) * sens * 2.0).clamp(MIN_BPM, MAX_BPM));
                self.loop_changed();
            }
            Bars => {
                let b = (self.s.bars.load(Ordering::Relaxed) as i32 + step).clamp(MIN_BARS as i32, MAX_BARS as i32);
                self.s.bars.store(b as u32, Ordering::Relaxed);
                self.loop_changed();
            }
            Click => self.s.click.store(delta > 0, Ordering::Relaxed),
            Record => self.set_recording(delta > 0),
            Export | ClearAll | Clear(_) => {}
            Source(i) => {
                let was = self.t(i).arm.load(Ordering::Relaxed);
                if was {
                    self.set_arm(i, false);
                }
                let cur = self.t(i).source.load(Ordering::Relaxed);
                let mut next = cycle_source(cur, step, self.bus.len());
                // Never the Studio's own output.
                if let Some(own) = self.bus.index_of("Studio") {
                    if next == own {
                        next = cycle_source(next, step, self.bus.len());
                    }
                }
                self.t(i).source.store(next, Ordering::Relaxed);
                if was {
                    self.set_arm(i, true);
                }
            }
            Arm(i) => self.set_arm(i, delta > 0),
            Mute(i) => self.t(i).mute.store(delta > 0, Ordering::Relaxed),
            Solo(i) => self.t(i).solo.store(delta > 0, Ordering::Relaxed),
            Level(i) => {
                let v = (self.t(i).level.get() + accelerate(delta) * sens * 0.05).clamp(0.0, 1.5);
                self.t(i).level.set(v);
            }
            Pan(i) => {
                let v = (self.t(i).pan.get() + accelerate(delta) * sens * 0.1).clamp(-1.0, 1.0);
                self.t(i).pan.set(v);
            }
        }
    }

    fn reset(&mut self, sel: Selection) {
        use Selection::*;
        match sel {
            Bpm => {
                self.s.bpm.set(DEFAULT_BPM);
                self.loop_changed();
            }
            Bars => {
                self.s.bars.store(4, Ordering::Relaxed);
                self.loop_changed();
            }
            Click => self.s.click.store(false, Ordering::Relaxed),
            Record => self.set_recording(false),
            Export => self.export(),
            ClearAll => {
                for i in 0..TRACKS {
                    self.clear_track(i);
                }
                self.status = "Every take cleared".into();
            }
            Source(i) => {
                self.set_arm(i, false);
                self.t(i).source.store(NO_SOURCE, Ordering::Relaxed);
            }
            Arm(i) => self.set_arm(i, false),
            Mute(i) => self.t(i).mute.store(false, Ordering::Relaxed),
            Solo(i) => self.t(i).solo.store(false, Ordering::Relaxed),
            Level(i) => self.t(i).level.set(1.0),
            Pan(i) => self.t(i).pan.set(0.0),
            Clear(i) => {
                self.clear_track(i);
                self.status = format!("Track {} cleared", i + 1);
            }
        }
    }

    fn kit_selection(&self, i: usize) -> Option<Selection> {
        let t = self.track;
        Some(match i {
            C_LEVEL => Selection::Level(t),
            C_PAN => Selection::Pan(t),
            C_BPM => Selection::Bpm,
            C_BARS => Selection::Bars,
            C_ARM => Selection::Arm(t),
            C_MUTE => Selection::Mute(t),
            C_SOLO => Selection::Solo(t),
            C_CLICK => Selection::Click,
            C_RECORD => Selection::Record,
            _ => return None,
        })
    }

    fn knob(&self, i: usize) -> Knob<'_> {
        let t = self.t(self.track);
        match i {
            C_LEVEL => Knob::F(&t.level, 0.0, 1.5),
            C_PAN => Knob::F(&t.pan, -1.0, 1.0),
            C_BPM => Knob::F(&self.s.bpm, MIN_BPM, MAX_BPM),
            C_BARS => Knob::UR(&self.s.bars, MIN_BARS, MAX_BARS),
            C_ARM => Knob::B(&t.arm),
            C_MUTE => Knob::B(&t.mute),
            C_SOLO => Knob::B(&t.solo),
            C_CLICK => Knob::B(&self.s.click),
            C_RECORD => Knob::B(&self.s.recording),
            _ => Knob::None,
        }
    }

    /// Bar and beat of the head, 1-based.
    fn position(&self) -> (u32, u32) {
        let frames = self.s.loop_len.load(Ordering::Relaxed).max(1);
        let head = self.s.head.load(Ordering::Relaxed) % frames;
        let beats = self.s.bars.load(Ordering::Relaxed).max(1) * 4;
        let beat = (head as f32 / frames as f32 * beats as f32) as u32;
        (beat / 4 + 1, beat % 4 + 1)
    }

    /// The native pads: TRACKS picks (bottom two rows) and arms (top two);
    /// MIX mutes (bottom) and solos (top). Physical order: row 0 is the top.
    fn pads(&mut self, layer: u8, grid: &[bool; 16]) {
        for p in 0..16 {
            if !grid[p] || self.prev_pads[p] {
                continue;
            }
            let top = p < 8;
            let i = if top { p } else { p - 8 };
            match (layer, top) {
                (0, false) => self.track = i,
                (0, true) => {
                    let on = !self.t(i).arm.load(Ordering::Relaxed);
                    self.set_arm(i, on);
                    if on && self.t(i).source.load(Ordering::Relaxed) == NO_SOURCE {
                        self.status = format!("Track {}: pick a Source in the menu first", i + 1);
                    }
                }
                (1, false) => { self.t(i).mute.fetch_xor(true, Ordering::Relaxed); }
                (1, true) => { self.t(i).solo.fetch_xor(true, Ordering::Relaxed); }
                _ => {}
            }
        }
        self.prev_pads = *grid;
    }
}

fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * 0.25 * std::f32::consts::PI;
    (a.cos(), a.sin())
}

impl PlayHost for StudioApp {
    fn kit_control_count(&self) -> usize {
        NUM_CONTROLS
    }
    fn kit_label(&self, i: usize) -> String {
        match i {
            C_TRACK => "Track".into(),
            _ => self.kit_selection(i).map(|s| self.leaf_name(s)).unwrap_or_default(),
        }
    }
    fn kit_value(&self, i: usize) -> String {
        if i == C_TRACK {
            return format!("{} {}", self.track + 1, self.source_name(self.track));
        }
        self.kit_selection(i).map(|s| self.leaf_value(s)).unwrap_or_default()
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        if i == C_TRACK { None } else { self.knob(i).norm() }
    }
    fn kit_stepped(&self, i: usize) -> bool {
        i == C_TRACK || self.knob(i).stepped()
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        if i == C_TRACK {
            if delta != 0 {
                self.track = (self.track as i32 + delta.signum()).rem_euclid(TRACKS as i32) as usize;
            }
            return;
        }
        if let Some(sel) = self.kit_selection(i) {
            self.edit(sel, delta);
        }
    }
    fn kit_reset(&mut self, i: usize) {
        if let Some(sel) = self.kit_selection(i) {
            self.reset(sel);
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        if i == C_TRACK {
            return;
        }
        self.knob(i).set(v.clamp(0.0, 1.0));
        if matches!(i, C_BPM | C_BARS) {
            self.loop_changed();
        }
    }
    fn kit_line(&self) -> String {
        self.status.clone()
    }
    fn kit_pad_label(&self, layer: u8, pad: usize) -> String {
        let top = pad < 8;
        let i = if top { pad } else { pad - 8 };
        match (layer, top) {
            (0, false) => format!("T{}", i + 1),
            (0, true) => format!("arm {}", i + 1),
            (1, false) => format!("mute {}", i + 1),
            (1, true) => format!("solo {}", i + 1),
            _ => String::new(),
        }
    }
    fn kit_pad_color(&self, layer: u8, pad: usize, held: bool) -> PadColor {
        let top = pad < 8;
        let i = if top { pad } else { pad - 8 };
        let t = self.t(i);
        if held {
            return PadColor::Red;
        }
        match (layer, top) {
            (0, false) => if i == self.track { PadColor::Yellow } else if t.len.load(Ordering::Relaxed) > 0 { PadColor::Blue } else { PadColor::Off },
            (0, true) => if t.arm.load(Ordering::Relaxed) { PadColor::Red } else if t.source.load(Ordering::Relaxed) != NO_SOURCE { PadColor::Blue } else { PadColor::Off },
            (1, false) => if t.mute.load(Ordering::Relaxed) { PadColor::Yellow } else { PadColor::Off },
            (1, true) => if t.solo.load(Ordering::Relaxed) { PadColor::Green } else { PadColor::Off },
            _ => PadColor::Off,
        }
    }
}

impl App for StudioApp {
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(self.instrument_settings())
    }
    fn controller_adjust(&mut self, index: usize, delta: i32) {
        self.adjust_setting(index, delta);
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        kit::settings_of(self)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        kit::adjust_in(self, index, delta)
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
    fn running(&self) -> Option<bool> {
        Some(self.s.playing.load(Ordering::Relaxed))
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.s.playing.load(Ordering::Relaxed) { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        let was = self.s.playing.load(Ordering::Relaxed);
        if was {
            self.s.playing.store(false, Ordering::Relaxed);
            self.s.recording.store(false, Ordering::Relaxed);
            self.s.head.store(0, Ordering::Relaxed);
            self.status = "Stopped".into();
        } else {
            self.s.playing.store(true, Ordering::Relaxed);
            self.status = "Playing".into();
        }
    }
    /// Keeps running while a take plays, a track is armed, or the Mixer wants it.
    fn needs_background_audio(&self) -> bool {
        self.s.playing.load(Ordering::Relaxed) || self.link.wanted() || self.export.is_some()
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.visible_rows()
            .iter()
            .map(|row| match row {
                Row::Group(g) => (self.group_name(*g), self.group_summary(*g), true),
                Row::Leaf(sel) => (self.leaf_name(*sel), self.leaf_value(*sel), false),
            })
            .collect()
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        if self.kit.menu {
            return crate::app::SlintExtra::None;
        }
        self.refresh_overviews();
        let col = self.kit.column(self);
        let frames = self.s.loop_len.load(Ordering::Relaxed).max(1);
        let head = (self.s.head.load(Ordering::Relaxed) % frames) as f32 / frames as f32;
        let (bar, beat) = self.position();
        let playing = self.s.playing.load(Ordering::Relaxed);
        let recording = self.s.recording.load(Ordering::Relaxed);
        let solo = (0..TRACKS).any(|i| self.t(i).solo.load(Ordering::Relaxed));
        // Per track: [state bits (1 armed, 2 silenced, 4 has source, 8 solo), live peak].
        let curve: Vec<[f32; 2]> = (0..TRACKS)
            .map(|i| {
                let t = self.t(i);
                let silenced = t.mute.load(Ordering::Relaxed) || (solo && !t.solo.load(Ordering::Relaxed));
                let bits = t.arm.load(Ordering::Relaxed) as u8 | (silenced as u8) << 1 | ((t.source.load(Ordering::Relaxed) != NO_SOURCE) as u8) << 2 | (t.solo.load(Ordering::Relaxed) as u8) << 3;
                [bits as f32, t.peak.get().clamp(0.0, 1.0)]
            })
            .collect();
        let with_takes = (0..TRACKS).filter(|&i| self.t(i).len.load(Ordering::Relaxed) > 0).count();
        let armed = (0..TRACKS).filter(|&i| self.t(i).arm.load(Ordering::Relaxed)).count();
        let peak = self.s.master_peak.get().clamp(0.0, 1.0);
        let db = if peak > 0.0001 { 20.0 * peak.log10() } else { -60.0 };
        crate::app::SlintExtra::Rove(crate::app::RoveExtra {
            graph: 41,
            curve,
            curve_hi: [head, self.track as f32],
            extras: self.overviews.clone(),
            leds: vec![0xDADADA; TRACKS],
            led_active: self.track as i32,
            kicker: "MULTITRACK".into(),
            title: format!("Track {} \u{B7} {}", self.track + 1, self.source_name(self.track)),
            layer: col.layer,
            tag_left: format!("{} \u{B7} BAR {bar}.{beat}", if recording { "\u{25CF} RECORDING" } else if playing { "PLAYING" } else { "STOPPED" }),
            tag_right: format!("{} TAKES \u{B7} {} ARMED \u{B7} {:.0} BPM \u{B7} {} BARS", with_takes, armed, self.s.bpm.get(), self.s.bars.load(Ordering::Relaxed)),
            dials: col.dials,
            footer: self.status.clone(),
            level: ((db + 48.0) / 48.0).clamp(0.0, 1.0),
            level_text: format!("{db:.1} dB"),
            picture_height: 200,
            tall: true,
            ..Default::default()
        })
    }

    fn tick(&mut self, input: &Input) {
        self.poll_export();
        self.follow_link();
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        if let Some(layer) = step.native {
            self.pads(layer, &step.input.grid);
        } else {
            self.prev_pads = [false; 16];
        }
        if step.menu {
            let input = &step.input;
            let rows = self.visible_rows();
            self.list.navigate_input(input, rows.len(), self.nav_speed.get() as i32);
            let current = rows.get(self.list.selected).copied();
            if input.knob1_press {
                match current {
                    Some(Row::Group(g)) => self.expanded[g] = true,
                    Some(Row::Leaf(sel @ (Selection::Export | Selection::ClearAll | Selection::Clear(_)))) => self.reset(sel),
                    Some(Row::Leaf(Selection::Record)) => {
                        let on = !self.s.recording.load(Ordering::Relaxed);
                        self.set_recording(on);
                    }
                    _ => {}
                }
            }
            if let Some(Row::Leaf(sel)) = current {
                self.edit(sel, input.knob2);
                if input.knob2_press {
                    self.reset(sel);
                }
            }
        } else if step.input.knob1_press {
            // OK on the play view: record on / off.
            let on = !self.s.recording.load(Ordering::Relaxed);
            self.set_recording(on);
        }
        self.link.set_transport(self.s.playing.load(Ordering::Relaxed), self.s.recording.load(Ordering::Relaxed));
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(StudioProcessor {
            s: Arc::clone(&self.s),
            bus: Arc::clone(&self.bus),
            bus_out: Arc::clone(&self.bus_out),
            mix_level: Arc::clone(&self.mix_level),
            ext_mix_level: Arc::clone(&self.ext_mix_level),
            click_phase: 0,
            srcs: vec![0.0; 2048 * TRACKS],
            src_len: [0; TRACKS],
            own: self.bus.index_of("Studio").unwrap_or(NO_SOURCE),
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new("Studio", Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INK)).draw(fb).ok();
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let rows = self.visible_rows();
        let display: Vec<(String, String)> = rows
            .iter()
            .map(|row| match row {
                Row::Group(g) => (format!("v {}", self.group_name(*g)), self.group_summary(*g)),
                Row::Leaf(sel) => (format!("    {}", self.leaf_name(*sel)), self.leaf_value(*sel)),
            })
            .collect();
        if self.kit.menu {
            self.list.draw_themed(fb, 16, 44, 24, 10, &display, BG, DIM, ACCENT);
        } else if let Some(col) = self.play_column() {
            let pal = kit::draw::Palette { bg: BG, ink: INK, accent: ACCENT, dim: DIM, faint: DIM };
            kit::draw::column(fb, &col, 16, 40, 370, 285, pal);
        }
        // Right: the eight tracks as bars of their takes.
        let frames = self.s.loop_len.load(Ordering::Relaxed).max(1);
        for i in 0..TRACKS {
            let y = 50 + i as i32 * 32;
            let len = self.t(i).len.load(Ordering::Relaxed);
            let w = (220.0 * len as f32 / frames as f32) as u32;
            Rectangle::new(Point::new(400, y), Size::new(220, 20)).into_styled(PrimitiveStyle::with_stroke(DIM, 1)).draw(fb).ok();
            if w > 0 {
                Rectangle::new(Point::new(400, y), Size::new(w, 20)).into_styled(PrimitiveStyle::with_fill(if i == self.track { ACCENT } else { DIM })).draw(fb).ok();
            }
            Text::new(&format!("{} {}", i + 1, self.source_name(i)), Point::new(404, y + 14), MonoTextStyle::new(&SPLEEN_6X12, INK)).draw(fb).ok();
        }
        let head = (self.s.head.load(Ordering::Relaxed) % frames) as f32 / frames as f32;
        Rectangle::new(Point::new(400 + (head * 220.0) as i32, 46), Size::new(1, 262)).into_styled(PrimitiveStyle::with_fill(ACCENT)).draw(fb).ok();
        Text::new(&self.status, Point::new(16, 337), dim).draw(fb).ok();
    }
}

struct StudioProcessor {
    s: Arc<Shared>,
    bus: Arc<AudioBus>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    click_phase: usize,
    /// This block of every track's source, copied in so the bus locks are short.
    srcs: Vec<f32>,
    src_len: [usize; TRACKS],
    own: usize,
}

impl AudioProcessor for StudioProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        let s = &self.s;
        let playing = s.playing.load(Ordering::Relaxed);
        let recording = s.recording.load(Ordering::Relaxed) && playing;
        let loop_len = s.loop_len.load(Ordering::Relaxed).max(1);
        let block = frames.min(2048);

        // Pull every sourced track's block (armed ones to record; the peak meter for all).
        for i in 0..TRACKS {
            self.src_len[i] = 0;
            let src = s.tracks[i].source.load(Ordering::Relaxed);
            if src == NO_SOURCE || src == self.own || !s.tracks[i].arm.load(Ordering::Relaxed) {
                continue;
            }
            if let Some(b) = self.bus.get(src) {
                if let Ok(b) = b.try_lock() {
                    let n = b.len().min(block);
                    self.srcs[i * 2048..i * 2048 + n].copy_from_slice(&b[..n]);
                    self.src_len[i] = n;
                }
            }
        }

        if !playing {
            s.master_peak.set(s.master_peak.get() * 0.9);
            for i in 0..TRACKS {
                s.tracks[i].peak.set(s.tracks[i].peak.get() * 0.9);
            }
            if let Ok(mut out) = self.bus_out.try_lock() {
                out.clear();
                out.resize(frames, 0.0);
            }
            return;
        }

        let solo = s.tracks.iter().any(|t| t.solo.load(Ordering::Relaxed));
        let mut head = s.head.load(Ordering::Relaxed) % loop_len;
        let mix = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0);
        let click = s.click.load(Ordering::Relaxed);
        let beat_len = (loop_len / (s.bars.load(Ordering::Relaxed).max(1) as usize * 4)).max(1);
        let mut takes: [Option<std::sync::MutexGuard<'_, Vec<f32>>>; TRACKS] = std::array::from_fn(|i| s.tracks[i].take.try_lock().ok());
        let mut peaks = [0.0f32; TRACKS];
        let mut master = 0.0f32;
        let mut mono_out = [0.0f32; 2048];

        for k in 0..frames {
            let (mut l, mut r) = (0.0f32, 0.0f32);
            for i in 0..TRACKS {
                let t = &s.tracks[i];
                let armed = recording && t.arm.load(Ordering::Relaxed) && self.src_len[i] > 0;
                let Some(take) = takes[i].as_mut() else { continue };
                if armed {
                    let x = self.srcs[i * 2048 + k % self.src_len[i]];
                    if head < take.len() {
                        take[head] = x;
                    } else if take.len() < take.capacity() && head == take.len() {
                        take.push(x);
                    } else if head > take.len() && take.len() < take.capacity() {
                        // Punching in past the end: silence up to here, then the sample.
                        while take.len() < head && take.len() < take.capacity() { take.push(0.0); }
                        if take.len() < take.capacity() { take.push(x); }
                    }
                    let len = t.len.load(Ordering::Relaxed);
                    if head + 1 > len { t.len.store((head + 1).min(take.len()), Ordering::Relaxed); }
                    peaks[i] = peaks[i].max(x.abs());
                    continue; // what is being recorded is heard live through the mixer
                }
                let silenced = t.mute.load(Ordering::Relaxed) || (solo && !t.solo.load(Ordering::Relaxed));
                if silenced || head >= t.len.load(Ordering::Relaxed) {
                    continue;
                }
                let x = take.get(head).copied().unwrap_or(0.0) * t.level.get();
                let (gl, gr) = pan_gains(t.pan.get());
                l += x * gl;
                r += x * gr;
                peaks[i] = peaks[i].max(x.abs());
            }
            if click && head % beat_len < 96 {
                let bar_start = head % (beat_len * 4) < 96;
                let f = if bar_start { 1760.0 } else { 1320.0 };
                let env = 1.0 - (head % beat_len) as f32 / 96.0;
                let c = (self.click_phase as f32 * f / sample_rate * std::f32::consts::TAU).sin() * 0.25 * env;
                self.click_phase += 1;
                l += c;
                r += c;
            } else {
                self.click_phase = 0;
            }
            let (l, r) = (l * mix, r * mix);
            master = master.max(l.abs().max(r.abs()));
            if k < 2048 { mono_out[k] = (l + r) * 0.5; }
            buffer[k * ch] += l;
            if ch > 1 { buffer[k * ch + 1] += r; }
            head = (head + 1) % loop_len;
        }
        drop(takes);
        s.head.store(head, Ordering::Relaxed);
        for i in 0..TRACKS {
            s.tracks[i].peak.set(peaks[i].max(s.tracks[i].peak.get() * 0.85));
        }
        s.master_peak.set(master.max(s.master_peak.get() * 0.85));
        if let Ok(mut out) = self.bus_out.try_lock() {
            out.clear();
            out.extend_from_slice(&mono_out[..frames.min(2048)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> (StudioApp, Arc<AudioBus>, Arc<StudioLink>) {
        let bus = Arc::new(AudioBus::new());
        let link = Arc::new(StudioLink::new());
        let a = StudioApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()), Arc::clone(&link));
        (a, bus, link)
    }

    fn run(a: &mut StudioApp, p: &mut Box<dyn AudioProcessor>, blocks: usize) -> f32 {
        let mut energy = 0.0;
        let mut buf = vec![0.0f32; 1024];
        for _ in 0..blocks {
            buf.fill(0.0);
            p.process(&mut buf, 2, SR);
            energy += buf.iter().map(|x| x * x).sum::<f32>();
            a.tick(&Input::default());
        }
        energy
    }

    #[test]
    fn an_armed_track_records_its_source_and_plays_it_back_in_the_loop() {
        let (mut a, bus, _link) = app();
        let src = bus.register("Plaits");
        *src.lock().unwrap() = vec![0.5; 512];
        a.s.bars.store(1, Ordering::Relaxed);
        a.s.bpm.set(240.0); // a 1 s loop
        a.loop_changed();
        a.t(0).source.store(bus.index_of("Plaits").unwrap(), Ordering::Relaxed);
        a.set_arm(0, true);
        a.set_recording(true);
        let mut p = a.audio_processor().unwrap();
        let silent = run(&mut a, &mut p, 10);
        assert_eq!(silent, 0.0, "while recording, the take is heard through the mixer, not twice");
        assert!(a.t(0).len.load(Ordering::Relaxed) > 5000, "the take grows");
        a.set_recording(false);
        a.set_arm(0, false);
        let played = run(&mut a, &mut p, 100); // round the loop, back over the take
        assert!(played > 1.0, "the take plays back: {played}");
        a.t(0).mute.store(true, Ordering::Relaxed);
        assert_eq!(run(&mut a, &mut p, 100), 0.0, "mute silences it");
    }

    #[test]
    fn the_mixer_arms_a_track_by_name_and_wakes_the_studio() {
        let (mut a, bus, link) = app();
        bus.register("Rings");
        link.toggle_arm("Rings");
        assert!(a.needs_background_audio(), "an armed app keeps the Studio running");
        a.tick(&Input::default());
        assert_eq!(a.source_name(0), "Rings");
        assert!(a.t(0).arm.load(Ordering::Relaxed));
        link.toggle_arm("Rings");
        a.tick(&Input::default());
        assert!(!a.t(0).arm.load(Ordering::Relaxed), "disarmed from outside");
        assert_eq!(a.source_name(0), "Rings", "the track keeps its source");
    }

    #[test]
    fn the_loop_follows_bpm_and_bars_and_takes_fit_it() {
        let (mut a, _bus, _link) = app();
        a.s.bpm.set(120.0);
        a.s.bars.store(2, Ordering::Relaxed);
        a.loop_changed();
        assert_eq!(a.s.loop_len.load(Ordering::Relaxed), 48_000 * 4);
        a.s.bars.store(MAX_BARS, Ordering::Relaxed);
        a.s.bpm.set(MIN_BPM);
        a.loop_changed();
        assert!(a.s.loop_len.load(Ordering::Relaxed) <= MAX_LOOP);
    }

    #[test]
    fn the_rove_screen_shows_every_track_and_the_head() {
        let (mut a, _bus, _link) = app();
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        run(&mut a, &mut p, 3);
        match a.slint_extra() {
            crate::app::SlintExtra::Rove(r) => {
                assert_eq!(r.graph, 41);
                assert_eq!(r.curve.len(), TRACKS);
                assert_eq!(r.extras.len(), TRACKS);
                assert!(r.curve_hi[0] > 0.0, "the head moved");
            }
            _ => panic!("the Rove screen"),
        }
    }

    #[test]
    fn pads_pick_arm_mute_and_solo_tracks() {
        let (mut a, bus, _link) = app();
        bus.register("Beads");
        a.t(2).source.store(0, Ordering::Relaxed);
        let pad = |i: usize| Input { grid: std::array::from_fn(|g| g == i), ..Default::default() };
        a.tick(&pad(8 + 2));
        assert_eq!(a.track, 2, "bottom pads pick the track");
        a.tick(&Input::default());
        a.tick(&pad(2));
        assert!(a.t(2).arm.load(Ordering::Relaxed), "top pads arm");
        a.tick(&Input::default());
        a.toggle_grid_mode();
        a.tick(&pad(8 + 2));
        assert!(a.t(2).mute.load(Ordering::Relaxed), "MIX layer: bottom pads mute");
        a.tick(&Input::default());
        a.tick(&pad(2));
        assert!(a.t(2).solo.load(Ordering::Relaxed), "MIX layer: top pads solo");
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(StudioApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get(), ctx.get()))
}
