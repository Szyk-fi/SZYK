//! The camera apps' shared body. Gesture, Face, Crowd and Color/Motion differ only in what they measure
//! (`CamKind`); everything else is here once: the touch screen (live preview with overlays, one row per output
//! with a live bar, buttons at least 36 px high), the camera/source/rate/latency controls, calibration (learn a
//! range, set neutral, invert, reset), saved mappings, the mod-bus outputs and the privacy switch.
//!
//! Threads: the vision thread (hub.rs) calls the subscriber below with each analysis, which writes the bank's
//! atomics; the audio thread (`CamProcessor::process`) only reads those atomics and writes mod-bus sources, with
//! no allocation, lock or wait; the UI thread (`tick`, `draw`) reads the latest analysis for the screen.

use super::analysis::Analysis;
use super::bank::{Bank, ChanSpec, Kind};
use super::frame::Frame;
use super::hub::{Hub, SourceSpec, FPS_CHOICES, RES};
use crate::app::{App, Input, Param, RowShape, SlintExtra};
use crate::apps::kids_kit::{self as kit, Size2};
use crate::audio::AudioProcessor;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::Pixel;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

/// The smallest a touch target may be (logical pixels of the 640x360 canvas; 1.25 physical pixels each on the
/// 800x480 panel).
pub const MIN_TOUCH: i32 = 36;

/// What differs between camera apps.
pub trait CamKind: Send {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    /// Which analyses this app needs (`W_*` bits).
    fn mask(&self) -> u32;
    fn specs(&self) -> &'static [ChanSpec];
    /// Called on the vision thread with each analysis; fills `raw` (in `specs` order; gates 0/1, triggers 1 for a
    /// pulse). Built once and moved to the vision thread.
    fn extractor(&self) -> Box<dyn FnMut(&Analysis, &mut [f32]) + Send>;
    /// Draws on the preview.
    fn overlay(&self, a: &Analysis, p: &mut Painter);
    /// One or two lines of plain text about what was found, under the preview.
    fn readout(&self, a: &Analysis) -> String;
    fn accent(&self) -> (u8, u8, u8);
    /// Extra settings rows: label, shown value, position 0..1.
    fn extras(&self) -> Vec<(&'static str, String, f32)> {
        Vec::new()
    }
    fn adjust_extra(&self, _i: usize, _delta: i32) {}
    fn set_extra(&self, _label: &str, _norm: f32) {}
    /// Where this app's notes go, for apps that play notes: shown as a "Plays" row with the settings of the
    /// chosen instrument listed under it, like every note source.
    fn route(&self) -> Option<&crate::note_bus::NoteRoute> {
        None
    }
    /// Audio-side extras (notes, a clock) that read the bank.
    fn audio(&self, _bank: &Arc<Bank>) -> Option<Box<dyn AudioExtra>> {
        None
    }
}

/// Runs on the audio thread after the channels are published. Must not allocate, lock or wait.
pub trait AudioExtra: Send {
    fn process(&mut self, bank: &Bank, frames: usize, sample_rate: f32);
}

/// Draws in picture coordinates (0..1) on the preview rectangle.
pub struct Painter<'a> {
    pub fb: &'a mut FrameBuffer,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub color: Rgb565,
}

impl Painter<'_> {
    pub fn px(&self, nx: f32, ny: f32) -> (i32, i32) {
        (self.x + (nx * self.w as f32) as i32, self.y + (ny * self.h as f32) as i32)
    }
    pub fn dot(&mut self, nx: f32, ny: f32, r: i32, c: Rgb565) {
        let (x, y) = self.px(nx, ny);
        if x >= self.x - 2 && x <= self.x + self.w + 2 && y >= self.y - 2 && y <= self.y + self.h + 2 {
            kit::circle(self.fb, x, y, r, c);
        }
    }
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), c: Rgb565) {
        let (x0, y0) = self.px(a.0, a.1);
        let (x1, y1) = self.px(b.0, b.1);
        if [x0, x1].iter().all(|x| *x > self.x - self.w && *x < self.x + 2 * self.w) && [y0, y1].iter().all(|y| *y > self.y - self.h && *y < self.y + 2 * self.h) {
            kit::line(self.fb, x0, y0, x1, y1, 1, c);
        }
    }
    pub fn rect(&mut self, b: [f32; 4], c: Rgb565) {
        let (x0, y0) = self.px(b[0].clamp(0.0, 1.0), b[1].clamp(0.0, 1.0));
        let (x1, y1) = self.px(b[2].clamp(0.0, 1.0), b[3].clamp(0.0, 1.0));
        kit::outline(self.fb, x0, y0, (x1 - x0).max(1), (y1 - y0).max(1), 0, 1, c);
    }
    pub fn label(&mut self, s: &str, nx: f32, ny: f32, c: Rgb565) {
        let (x, y) = self.px(nx, ny);
        kit::text(self.fb, s, x.clamp(self.x, self.x + self.w - 4), y.clamp(self.y, self.y + self.h - 12), Size2::Small, c, -1);
    }
}

/// Fits a frame into `w` x `h` at `x, y`, keeping its shape, nearest-neighbour. Returns the rectangle used.
pub fn blit(fb: &mut FrameBuffer, f: &Frame, x: i32, y: i32, w: i32, h: i32) -> (i32, i32, i32, i32) {
    let scale = (w as f32 / f.w as f32).min(h as f32 / f.h as f32);
    let (dw, dh) = (((f.w as f32 * scale) as i32).max(1), ((f.h as f32 * scale) as i32).max(1));
    let (dx, dy) = (x + (w - dw) / 2, y + (h - dh) / 2);
    let it = (0..dh).flat_map(move |j| {
        let sy = (j as usize * f.h / dh as usize).min(f.h - 1);
        (0..dw).map(move |i| {
            let sx = (i as usize * f.w / dw as usize).min(f.w - 1);
            let p = f.px(sx, sy);
            Pixel(Point::new(dx + i, dy + j), kit::rgb(p[0], p[1], p[2]))
        })
    });
    fb.draw_iter(it).ok();
    (dx, dy, dw, dh)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Camera,
    Source,
    Fps,
    Res,
    Latency,
    Mirror,
    Learn,
    Neutral,
    Invert,
    Reset,
    PagePrev,
    PageNext,
    Channel(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Btn {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub act: Act,
}

const PREVIEW: (i32, i32, i32, i32) = (8, 32, 320, 240);
const ROWS_X: i32 = 336;
const ROWS_Y: i32 = 32;
const ROW_H: i32 = 36;
const PAGE_ROWS: usize = 6;

pub fn layout() -> Vec<Btn> {
    let mut v = Vec::new();
    for i in 0..PAGE_ROWS {
        v.push(Btn { x: ROWS_X, y: ROWS_Y + i as i32 * ROW_H, w: 296, h: ROW_H, act: Act::Channel(i) });
    }
    let top = [Act::Camera, Act::Source, Act::Fps, Act::Res, Act::Latency, Act::Mirror];
    let bot = [Act::Learn, Act::Neutral, Act::Invert, Act::Reset, Act::PagePrev, Act::PageNext];
    for (row, acts) in [(278, top), (318, bot)] {
        for (i, a) in acts.iter().enumerate() {
            v.push(Btn { x: 10 + i as i32 * 104, y: row, w: 100, h: 38, act: *a });
        }
    }
    v
}

pub struct CamApp {
    kind: Box<dyn CamKind>,
    hub: Arc<Hub>,
    bank: Arc<Bank>,
    modbus: Arc<ModBus>,
    src: Vec<usize>,
    sub: Option<u64>,
    guard: Option<super::hub::WantGuard>,
    foreground: bool,
    background: bool,
    sel: usize,
    row: usize,
    page: usize,
    pointer_down: bool,
    sources: Vec<(String, SourceSpec)>,
    source_idx: usize,
    save: Option<PathBuf>,
    dirty_at: Option<Instant>,
    note: String,
    note_frames: u32,
    flash: Vec<u32>,
    last_fired: Vec<u32>,
    learn_started: Option<Instant>,
}

fn discover_sources(root: &std::path::Path) -> Vec<(String, SourceSpec)> {
    let mut v = vec![("Webcam".to_string(), SourceSpec::Webcam(0))];
    for dir in [root.join("assets/camera/samples"), root.join("saves/camera_ai/clips"), root.join("samples/camera")] {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir() || p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "y4m" | "jpg" | "jpeg" | "png"))).collect();
        files.sort();
        for p in files {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
            v.push((name, SourceSpec::Path(p)));
        }
    }
    v
}

impl CamApp {
    pub fn new(kind: Box<dyn CamKind>, hub: Arc<Hub>, modbus: Arc<ModBus>, root: PathBuf, save: Option<PathBuf>) -> CamApp {
        let id = kind.id();
        let bank = Bank::new(kind.specs());
        let src: Vec<usize> = kind.specs().iter().map(|s| modbus.declare_source(id, s.port).unwrap_or_else(|| panic!("mod bus has room for {}", s.port))).collect();
        let n = src.len();
        let mut extract = kind.extractor();
        let b = Arc::clone(&bank);
        let mut last_t: Option<f64> = None;
        let sub = hub.subscribe(move |a: &Analysis| {
            if !a.active {
                b.rest();
                last_t = None;
                return;
            }
            let mut raw = vec![0.0f32; n];
            extract(a, &mut raw);
            let dt = last_t.map(|t| (a.t - t) as f32).unwrap_or(0.03).clamp(0.001, 1.0);
            last_t = Some(a.t);
            b.push(&raw, dt);
        });
        let mut app = CamApp {
            kind,
            hub,
            bank,
            modbus,
            src,
            sub: Some(sub),
            guard: None,
            foreground: false,
            background: true,
            sel: 0,
            row: 0,
            page: 0,
            pointer_down: false,
            sources: discover_sources(&root),
            source_idx: 0,
            save,
            dirty_at: None,
            note: String::new(),
            note_frames: 0,
            flash: vec![0; n],
            last_fired: vec![0; n],
            learn_started: None,
        };
        app.load();
        app
    }

    /// Rows above the generic ones: "Plays" and the settings of the instrument it points at (note sources only).
    fn pre_rows(&self) -> usize {
        self.kind.route().map_or(0, |r| 1 + r.settings().len())
    }

    /// Edits row `row` of the whole list (Plays and its instrument's settings first, then the generic rows).
    fn edit_row(&mut self, row: usize, d: i32) {
        let pre = self.pre_rows();
        if row < pre {
            if let Some(r) = self.kind.route() {
                if row == 0 {
                    r.step(d);
                } else {
                    r.adjust(row - 1, d);
                }
            }
        } else {
            self.nudge(row - pre, d);
        }
    }

    fn spec(&self, i: usize) -> &ChanSpec {
        &self.kind.specs()[i.min(self.kind.specs().len() - 1)]
    }

    pub fn bank(&self) -> &Arc<Bank> {
        &self.bank
    }

    pub fn hub(&self) -> &Arc<Hub> {
        &self.hub
    }

    fn say(&mut self, s: impl Into<String>) {
        self.note = s.into();
        self.note_frames = 150;
    }

    fn update_want(&mut self) {
        let want = self.foreground || self.background;
        if want && self.guard.is_none() {
            self.guard = Some(self.hub.want(self.kind.mask()));
        } else if !want {
            self.guard = None;
        }
    }

    fn touch_dirty(&mut self) {
        self.dirty_at = Some(Instant::now());
    }

    // ---- settings rows (the generic list, and the knobs) ----

    fn labels(&self) -> Vec<String> {
        let mut v: Vec<String> = ["Camera", "Source", "Analysis rate", "Resolution", "Latency", "Mirror", "Background", "Smoothing", "Channel", "Low", "High", "Invert"].iter().map(|s| s.to_string()).collect();
        v.extend(self.kind.extras().iter().map(|e| e.0.to_string()));
        v
    }

    fn chan_range(&self, i: usize) -> (f32, f32) {
        let s = self.spec(i);
        let span = (s.hi - s.lo).abs().max(1e-3);
        (s.lo - span * 0.5, s.hi + span * 0.5)
    }

    fn value(&self, row: usize) -> String {
        let st = &self.hub.settings;
        let c = &self.bank.chans[self.sel.min(self.bank.chans.len() - 1)];
        match row {
            0 => (if st.permitted.load(Ordering::SeqCst) { "On" } else { "Off" }).into(),
            1 => self.sources[self.source_idx].0.clone(),
            2 => format!("{} fps", st.fps.load(Ordering::SeqCst)),
            3 => {
                let (w, h) = RES[(st.res.load(Ordering::SeqCst) as usize).min(2)];
                format!("{w}x{h}")
            }
            4 => (if st.low_latency.load(Ordering::SeqCst) { "Newest frame" } else { "Every frame" }).into(),
            5 => (if st.mirror.load(Ordering::SeqCst) { "On" } else { "Off" }).into(),
            6 => (if self.background { "On" } else { "Off" }).into(),
            7 => format!("{:.0}%", self.bank.smooth.get() * 100.0),
            8 => c.spec.label.to_string(),
            9 => format!("{:.2}", c.lo.get()),
            10 => format!("{:.2}", c.hi.get()),
            11 => (if c.invert.load(Ordering::Relaxed) { "On" } else { "Off" }).into(),
            n => self.kind.extras().get(n - 12).map(|e| e.1.clone()).unwrap_or_default(),
        }
    }

    fn nudge(&mut self, row: usize, d: i32) {
        let st = &self.hub.settings;
        let d = d.signum();
        let sel = self.sel.min(self.bank.chans.len() - 1);
        match row {
            0 => self.hub.set_permitted(d > 0),
            1 => {
                self.source_idx = (self.source_idx as i32 + d).rem_euclid(self.sources.len() as i32) as usize;
                self.hub.set_source(self.sources[self.source_idx].1.clone());
            }
            2 => {
                let i = FPS_CHOICES.iter().position(|f| *f == st.fps.load(Ordering::SeqCst)).unwrap_or(2) as i32;
                st.fps.store(FPS_CHOICES[(i + d).clamp(0, FPS_CHOICES.len() as i32 - 1) as usize], Ordering::SeqCst);
            }
            3 => {
                let i = st.res.load(Ordering::SeqCst) as i32;
                st.res.store((i + d).clamp(0, 2) as u32, Ordering::SeqCst);
            }
            4 => st.low_latency.store(d > 0, Ordering::SeqCst),
            5 => st.mirror.store(d > 0, Ordering::SeqCst),
            6 => self.background = d > 0,
            7 => self.bank.smooth.set((self.bank.smooth.get() + d as f32 * 0.05).clamp(0.0, 1.0)),
            8 => self.sel = (self.sel as i32 + d).rem_euclid(self.bank.chans.len() as i32) as usize,
            9 | 10 => {
                let (lo, hi) = self.chan_range(sel);
                let step = (hi - lo) / 50.0;
                let c = &self.bank.chans[sel];
                let a = if row == 9 { &c.lo } else { &c.hi };
                a.set((a.get() + d as f32 * step).clamp(lo, hi));
            }
            11 => self.bank.chans[sel].invert.store(d > 0, Ordering::Relaxed),
            n => self.kind.adjust_extra(n - 12, d),
        }
        self.touch_dirty();
    }

    fn act(&mut self, a: Act) {
        let sel = self.sel.min(self.bank.chans.len() - 1);
        match a {
            Act::Camera => {
                let on = !self.hub.settings.permitted.load(Ordering::SeqCst);
                self.hub.set_permitted(on);
                self.say(if on { "Camera allowed: frames stay in memory, nothing is saved or sent" } else { "Camera off" });
            }
            Act::Source => self.nudge(1, 1),
            Act::Fps => {
                let i = FPS_CHOICES.iter().position(|f| *f == self.hub.settings.fps.load(Ordering::SeqCst)).unwrap_or(2);
                self.hub.settings.fps.store(FPS_CHOICES[(i + 1) % FPS_CHOICES.len()], Ordering::SeqCst);
            }
            Act::Res => {
                let i = self.hub.settings.res.load(Ordering::SeqCst);
                self.hub.settings.res.store((i + 1) % 3, Ordering::SeqCst);
            }
            Act::Latency => {
                let v = self.hub.settings.low_latency.load(Ordering::SeqCst);
                self.hub.settings.low_latency.store(!v, Ordering::SeqCst);
            }
            Act::Mirror => {
                let v = self.hub.settings.mirror.load(Ordering::SeqCst);
                self.hub.settings.mirror.store(!v, Ordering::SeqCst);
            }
            Act::Learn => {
                if self.bank.learning.load(Ordering::Relaxed) == sel as i32 {
                    let set = self.bank.end_learn();
                    self.say(if set { "Range learnt" } else { "No movement seen: range kept" });
                } else {
                    self.bank.begin_learn(sel);
                    self.learn_started = Some(Instant::now());
                    self.say("Learning: move through the whole range, then tap LEARN again");
                }
            }
            Act::Neutral => {
                self.bank.centre_on_current(sel);
                self.say("Neutral set to the current reading");
            }
            Act::Invert => {
                let c = &self.bank.chans[sel];
                let v = c.invert.load(Ordering::Relaxed);
                c.invert.store(!v, Ordering::Relaxed);
            }
            Act::Reset => {
                self.bank.reset_calibration(sel);
                self.say("Calibration reset");
            }
            Act::PagePrev => self.page = self.page.saturating_sub(1),
            Act::PageNext => self.page = (self.page + 1).min(self.pages() - 1),
            Act::Channel(i) => {
                let n = self.page * PAGE_ROWS + i;
                if n < self.bank.chans.len() {
                    self.sel = n;
                }
            }
        }
        self.touch_dirty();
    }

    fn pages(&self) -> usize {
        self.bank.chans.len().div_ceil(PAGE_ROWS).max(1)
    }

    /// Every touch target on the main screen, for tests.
    pub fn touch_targets(&self) -> Vec<Btn> {
        layout()
    }

    // ---- saved mappings ----

    fn params(&self) -> Vec<Param> {
        let st = &self.hub.settings;
        let mut v = vec![
            Param { label: "Analysis rate".into(), value: self.value(2), norm: Some(FPS_CHOICES.iter().position(|f| *f == st.fps.load(Ordering::SeqCst)).unwrap_or(2) as f32 / (FPS_CHOICES.len() - 1) as f32) },
            Param { label: "Resolution".into(), value: self.value(3), norm: Some(st.res.load(Ordering::SeqCst) as f32 / 2.0) },
            Param { label: "Latency".into(), value: self.value(4), norm: Some(st.low_latency.load(Ordering::SeqCst) as u8 as f32) },
            Param { label: "Mirror".into(), value: self.value(5), norm: Some(st.mirror.load(Ordering::SeqCst) as u8 as f32) },
            Param { label: "Background".into(), value: self.value(6), norm: Some(self.background as u8 as f32) },
            Param { label: "Smoothing".into(), value: self.value(7), norm: Some(self.bank.smooth.get()) },
            Param { label: "Source".into(), value: self.sources[self.source_idx].0.clone(), norm: Some(self.source_idx as f32) },
        ];
        for (i, c) in self.bank.chans.iter().enumerate() {
            let (lo, hi) = self.chan_range(i);
            let n = |x: f32| ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
            v.push(Param { label: format!("{} low", c.spec.label), value: format!("{:.3}", c.lo.get()), norm: Some(n(c.lo.get())) });
            v.push(Param { label: format!("{} high", c.spec.label), value: format!("{:.3}", c.hi.get()), norm: Some(n(c.hi.get())) });
            v.push(Param { label: format!("{} invert", c.spec.label), value: String::new(), norm: Some(c.invert.load(Ordering::Relaxed) as u8 as f32) });
        }
        for e in self.kind.extras() {
            v.push(Param { label: e.0.into(), value: e.1, norm: Some(e.2) });
        }
        v
    }

    fn apply(&mut self, saved: &[Param]) {
        let st = &self.hub.settings;
        for p in saved {
            let Some(n) = p.norm.filter(|n| n.is_finite()) else { continue };
            match p.label.as_str() {
                "Analysis rate" => st.fps.store(FPS_CHOICES[((n * (FPS_CHOICES.len() - 1) as f32).round() as usize).min(FPS_CHOICES.len() - 1)], Ordering::SeqCst),
                "Resolution" => st.res.store(((n * 2.0).round() as u32).min(2), Ordering::SeqCst),
                "Latency" => st.low_latency.store(n >= 0.5, Ordering::SeqCst),
                "Mirror" => st.mirror.store(n >= 0.5, Ordering::SeqCst),
                "Background" => self.background = n >= 0.5,
                "Smoothing" => self.bank.smooth.set(n.clamp(0.0, 1.0)),
                "Source" => {
                    if let Some(i) = self.sources.iter().position(|s| s.0 == p.value) {
                        self.source_idx = i;
                        self.hub.set_source(self.sources[i].1.clone());
                    }
                }
                l => {
                    let found = self.bank.chans.iter().enumerate().find_map(|(i, c)| {
                        let base = c.spec.label;
                        l.strip_prefix(base).and_then(|rest| match rest {
                            " low" | " high" | " invert" => Some((i, rest)),
                            _ => None,
                        })
                    });
                    if let Some((i, what)) = found {
                        let (lo, hi) = self.chan_range(i);
                        let v = lo + n.clamp(0.0, 1.0) * (hi - lo);
                        let c = &self.bank.chans[i];
                        match what {
                            " low" => c.lo.set(v),
                            " high" => c.hi.set(v),
                            _ => c.invert.store(n >= 0.5, Ordering::Relaxed),
                        }
                    } else {
                        self.kind.set_extra(l, n);
                    }
                }
            }
        }
    }

    fn load(&mut self) {
        let Some(path) = self.save.clone() else { return };
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        let Some(list) = v.get("params").and_then(|p| p.as_array()) else { return };
        let saved: Vec<Param> = list
            .iter()
            .filter_map(|e| Some(Param { label: e.get("label")?.as_str()?.to_string(), value: e.get("value").and_then(|x| x.as_str()).unwrap_or("").to_string(), norm: e.get("norm").and_then(|x| x.as_f64()).map(|x| x as f32) }))
            .collect();
        self.apply(&saved);
    }

    pub fn save_now(&mut self) -> std::io::Result<()> {
        let Some(path) = self.save.clone() else { return Ok(()) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let list: Vec<serde_json::Value> = self.params().iter().map(|p| serde_json::json!({"label": p.label, "value": p.value, "norm": p.norm})).collect();
        std::fs::write(path, serde_json::to_string_pretty(&serde_json::json!({"version": 1, "params": list}))?)?;
        self.dirty_at = None;
        Ok(())
    }

    fn flush_if_quiet(&mut self) {
        if self.dirty_at.is_some_and(|t| t.elapsed().as_millis() > 800) {
            if let Err(e) = self.save_now() {
                self.say(format!("Could not save: {e}"));
                self.dirty_at = None;
            }
        }
    }
}

impl Drop for CamApp {
    fn drop(&mut self) {
        if let Some(id) = self.sub.take() {
            self.hub.unsubscribe(id);
        }
        let _ = self.save_now();
    }
}

fn col((r, g, b): (u8, u8, u8)) -> Rgb565 {
    kit::rgb(r, g, b)
}

impl App for CamApp {
    fn hint(&self) -> String {
        "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} KNOB 1 CHANNEL \u{B7} TOUCH BUTTONS".into()
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut v = Vec::new();
        if let Some(r) = self.kind.route() {
            v.push(("Plays".to_string(), r.label(), false));
            v.extend(r.settings().into_iter().map(|x| (format!("  {}", x.label), x.value, false)));
        }
        v.extend(self.labels().into_iter().enumerate().map(|(i, l)| (l, self.value(i), false)));
        v
    }

    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let st = &self.hub.settings;
        let sel = self.sel.min(self.bank.chans.len() - 1);
        let (rl, rh) = self.chan_range(sel);
        let c = &self.bank.chans[sel];
        let mut v = vec![
            RowShape::Toggle(st.permitted.load(Ordering::SeqCst)),
            RowShape::choice(self.source_idx, self.sources.len()),
            RowShape::slider(st.fps.load(Ordering::SeqCst) as f32, 5.0, 30.0),
            RowShape::choice(st.res.load(Ordering::SeqCst) as usize, 3),
            RowShape::choice(!st.low_latency.load(Ordering::SeqCst) as usize, 2),
            RowShape::Toggle(st.mirror.load(Ordering::SeqCst)),
            RowShape::Toggle(self.background),
            RowShape::Slider(self.bank.smooth.get()),
            RowShape::choice(sel, self.bank.chans.len()),
            RowShape::slider(c.lo.get(), rl, rh),
            RowShape::slider(c.hi.get(), rl, rh),
            RowShape::Toggle(c.invert.load(Ordering::Relaxed)),
        ];
        v.extend(self.kind.extras().iter().map(|e| RowShape::Slider(e.2)));
        match self.kind.route() {
            Some(r) => {
                let mut pre = vec![RowShape::Plain];
                let listed = r.settings().len();
                let mut shapes: Vec<RowShape> = r.shapes();
                shapes.resize(listed, RowShape::Plain);
                pre.extend(shapes);
                pre.extend(v);
                pre
            }
            None => v,
        }
    }

    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if index < self.pre_rows() + self.labels().len() {
            self.edit_row(index, delta);
        }
    }

    fn slint_selected(&self) -> usize {
        self.row.min((self.pre_rows() + self.labels().len()).saturating_sub(1))
    }

    fn instance_params(&self) -> Vec<Param> {
        self.params()
    }

    fn restore_params(&mut self, saved: &[Param]) {
        self.apply(saved);
    }

    fn needs_background_audio(&self) -> bool {
        self.background && self.hub.settings.permitted.load(Ordering::SeqCst)
    }

    fn running(&self) -> Option<bool> {
        Some(self.hub.settings.permitted.load(Ordering::SeqCst))
    }

    fn toggle_running(&mut self) {
        self.act(Act::Camera);
    }

    fn on_enter(&mut self) {
        self.foreground = true;
        self.update_want();
    }

    fn on_exit(&mut self) {
        self.foreground = false;
        self.pointer_down = false;
        self.update_want();
        let _ = self.save_now();
    }

    fn background_tick(&mut self) {
        self.update_want();
        self.flush_if_quiet();
    }

    fn wants_fullscreen(&self) -> bool {
        true
    }

    fn tick(&mut self, input: &Input) {
        let n = self.pre_rows() + self.labels().len();
        if input.navigation_steps != 0 {
            self.row = (self.row as i32 + input.navigation_steps.signum()).clamp(0, n as i32 - 1) as usize;
        }
        if input.knob1 != 0 {
            self.sel = (self.sel as i32 + input.knob1.signum()).rem_euclid(self.bank.chans.len() as i32) as usize;
            self.page = self.sel / PAGE_ROWS;
        }
        if input.knob2 != 0 {
            self.edit_row(self.row.min(n - 1), input.knob2.signum());
        }
        if input.knob2_press {
            self.bank.reset_calibration(self.sel);
        }
        self.update_want();
        self.flush_if_quiet();
        if self.note_frames > 0 {
            self.note_frames -= 1;
        }
        for (i, c) in self.bank.chans.iter().enumerate() {
            let f = c.fired.load(Ordering::Relaxed);
            if f != self.last_fired[i] {
                self.last_fired[i] = f;
                self.flash[i] = 6;
            } else if self.flash[i] > 0 {
                self.flash[i] -= 1;
            }
        }
    }

    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.pointer_down = false;
            return;
        }
        if self.pointer_down {
            return;
        }
        self.pointer_down = true;
        let (xi, yi) = (x as i32, y as i32);
        if let Some(b) = layout().into_iter().find(|b| xi >= b.x && xi < b.x + b.w && yi >= b.y && yi < b.y + b.h) {
            self.act(b.act);
        }
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        let accent = col(self.kind.accent());
        let look = super::camlook::look(self.kind.id());
        let (bg, panel, dim) = (look.bg, look.panel, look.dim);
        let a = self.hub.latest();
        kit::clear(fb, bg);
        // Header: name, source and rates, the camera indicator.
        kit::text(fb, &self.kind.name().to_uppercase(), 10, 8, Size2::Medium, look.title, -1);
        kit::rect(fb, 10, 27, 120, 2, accent);
        let permitted = self.hub.settings.permitted.load(Ordering::SeqCst);
        let on = self.hub.camera_on();
        let file_running = a.active && !on;
        let st = &self.hub.stats;
        let info = if a.active { format!("{}  {:.0} fps  {:.0} ms", st.source_name.lock().map(|s| s.clone()).unwrap_or_default(), st.analysis_fps.get(), st.latency_ms.get()) } else { String::new() };
        kit::text(fb, &info, 330, 11, Size2::Small, dim, 0);
        if on {
            kit::circle(fb, 560, 15, 6, kit::rgb(235, 40, 40));
            kit::text(fb, "CAMERA ON", 572, 9, Size2::Medium, kit::rgb(255, 120, 120), -1);
        } else if file_running {
            kit::circle(fb, 560, 15, 6, accent);
            kit::text(fb, "FILE", 572, 9, Size2::Medium, accent, -1);
        } else {
            kit::text(fb, if permitted { "WAITING" } else { "CAMERA OFF" }, 628, 9, Size2::Medium, dim, 1);
        }
        // Preview.
        let (px, py, pw, ph) = PREVIEW;
        kit::rect(fb, px, py, pw, ph, kit::rgb(4, 5, 7));
        super::camlook::frame(fb, &look, px, py, pw, ph, accent);
        match (&a.preview, a.active) {
            (Some(f), true) => {
                let (dx, dy, dw, dh) = blit(fb, f, px, py, pw, ph);
                let mut p = Painter { fb, x: dx, y: dy, w: dw, h: dh, color: accent };
                self.kind.overlay(&a, &mut p);
            }
            _ => {
                let msg = if !permitted && matches!(self.hub.source(), SourceSpec::Webcam(_)) { "CAMERA IS OFF" } else { "WAITING FOR A PICTURE" };
                kit::text(fb, msg, px + pw / 2, py + ph / 2 - 14, Size2::Medium, dim, 0);
                let sub = if !permitted && matches!(self.hub.source(), SourceSpec::Webcam(_)) { "tap CAMERA to allow it, or pick a file source" } else { "" };
                kit::text(fb, sub, px + pw / 2, py + ph / 2 + 8, Size2::Small, dim, 0);
            }
        }
        // Channel rows.
        let sel = self.sel.min(self.bank.chans.len() - 1);
        for i in 0..PAGE_ROWS {
            let n = self.page * PAGE_ROWS + i;
            let y = ROWS_Y + i as i32 * ROW_H;
            let Some(c) = self.bank.chans.get(n) else { continue };
            let selected = n == sel;
            kit::round_rect(fb, ROWS_X, y + 1, 296, ROW_H - 2, look.radius, if selected { kit::blend(panel, accent, 0.28) } else { panel });
            kit::text(fb, c.spec.label, ROWS_X + 8, y + 5, Size2::Small, if selected { kit::WHITE } else { dim }, -1);
            let (bx, by, bw) = (ROWS_X + 8, y + 21, 190);
            kit::rect(fb, bx, by, bw, 8, kit::rgb(8, 9, 12));
            match c.spec.kind {
                Kind::Cv => super::camlook::cv_bar(fb, &look, bx, by, bw, c.val.get(), accent),
                Kind::Bipolar => {
                    let v = c.val.get().clamp(-1.0, 1.0);
                    let (x0, w) = if v >= 0.0 { (bx + bw / 2, (v * bw as f32 / 2.0) as i32) } else { (bx + bw / 2 + (v * bw as f32 / 2.0) as i32, (-v * bw as f32 / 2.0) as i32) };
                    kit::rect(fb, x0, by, w.max(1), 8, accent);
                    kit::rect(fb, bx + bw / 2, by - 2, 1, 12, dim);
                }
                Kind::Gate | Kind::Threshold => {
                    if c.val.get() > 0.5 {
                        kit::rect(fb, bx, by, bw, 8, accent);
                    }
                    if c.spec.kind == Kind::Threshold {
                        // Where the threshold sits on the raw range, so calibrating it is visible.
                        let n = if (c.hi.get() - c.lo.get()).abs() < 1e-6 { 0.0 } else { ((c.raw.get() - c.lo.get()) / (c.hi.get() - c.lo.get())).clamp(0.0, 1.0) };
                        kit::rect(fb, bx + (n * (bw - 2) as f32) as i32, by - 2, 2, 12, kit::WHITE);
                    }
                }
                Kind::Trigger => {
                    if self.flash[n] > 0 {
                        kit::rect(fb, bx, by, bw, 8, accent);
                    }
                }
            }
            let shown = match c.spec.kind {
                Kind::Gate => (if c.val.get() > 0.5 { "ON" } else { "off" }).to_string(),
                Kind::Threshold => format!("{}{:+.2}", if c.val.get() > 0.5 { "ON " } else { "" }, c.raw.get()),
                Kind::Trigger => format!("{}", c.fired.load(Ordering::Relaxed)),
                _ => format!("{:+.2}", c.raw.get()),
            };
            kit::text(fb, &shown, ROWS_X + 288, y + 5, Size2::Small, if selected { kit::WHITE } else { dim }, 1);
            if self.bank.learning.load(Ordering::Relaxed) == n as i32 {
                kit::text(fb, "LEARNING", ROWS_X + 288, y + 20, Size2::Small, kit::rgb(255, 200, 60), 1);
            } else if c.invert.load(Ordering::Relaxed) {
                kit::text(fb, "INV", ROWS_X + 288, y + 20, Size2::Small, dim, 1);
            }
        }
        // Readout / notice line.
        let line = if self.note_frames > 0 { self.note.clone() } else { let e = self.hub.status(); if a.error.is_some() { a.error.clone().unwrap_or_default() } else if !e.is_empty() && e != "running" && e != "off" { e } else { self.kind.readout(&a) } };
        let c = &self.bank.chans[sel];
        kit::text(fb, &line.chars().take(52).collect::<String>(), 16, 276 - 14, Size2::Small, if self.note_frames > 0 { accent } else { dim }, -1);
        let cal = format!("{}  raw {:+.2}  {:.2}..{:.2}  page {}/{}", c.spec.label, c.raw.get(), c.lo.get(), c.hi.get(), self.page + 1, self.pages());
        kit::text(fb, &cal, ROWS_X, ROWS_Y + PAGE_ROWS as i32 * ROW_H + 2, Size2::Small, dim, -1);
        // Buttons.
        let st = &self.hub.settings;
        for b in layout().into_iter().filter(|b| !matches!(b.act, Act::Channel(_))) {
            let (label, lit): (String, bool) = match b.act {
                Act::Camera => (format!("CAMERA {}", if permitted { "ON" } else { "OFF" }), permitted),
                Act::Source => (format!("SRC {}", self.sources[self.source_idx].0.chars().take(8).collect::<String>().to_uppercase()), false),
                Act::Fps => (format!("RATE {}", st.fps.load(Ordering::SeqCst)), false),
                Act::Res => (format!("RES {}", RES[(st.res.load(Ordering::SeqCst) as usize).min(2)].0), false),
                Act::Latency => (if st.low_latency.load(Ordering::SeqCst) { "LATENCY LOW".into() } else { "EVERY FRAME".into() }, false),
                Act::Mirror => (format!("MIRROR {}", if st.mirror.load(Ordering::SeqCst) { "ON" } else { "OFF" }), st.mirror.load(Ordering::SeqCst)),
                Act::Learn => (if self.bank.learning.load(Ordering::Relaxed) >= 0 { "STOP LEARN".into() } else { "LEARN".into() }, self.bank.learning.load(Ordering::Relaxed) >= 0),
                Act::Neutral => ("NEUTRAL".into(), false),
                Act::Invert => ("INVERT".into(), self.bank.chans[sel].invert.load(Ordering::Relaxed)),
                Act::Reset => ("RESET".into(), false),
                Act::PagePrev => ("\u{25C0} PAGE".replace('\u{25C0}', "<"), false),
                Act::PageNext => ("PAGE >".into(), false),
                Act::Channel(_) => unreachable!(),
            };
            kit::round_rect(fb, b.x, b.y, b.w, b.h, look.radius + 1, if lit { accent } else { panel });
            kit::text(fb, &label, b.x + b.w / 2, b.y + 13, Size2::Small, if lit { bg } else { kit::WHITE }, 0);
        }
        let _ = (WIDTH, HEIGHT);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        let mut fb = FrameBuffer::new();
        self.draw(&mut fb);
        kit::screen_extra(&fb)
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let n = self.src.len();
        Some(Box::new(CamProcessor {
            bank: Arc::clone(&self.bank),
            modbus: Arc::clone(&self.modbus),
            src: self.src.clone(),
            slew: vec![0.0; n],
            pulse: vec![0; n],
            seen: vec![0; n],
            extra: self.kind.audio(&self.bank),
        }))
    }
}

struct CamProcessor {
    bank: Arc<Bank>,
    modbus: Arc<ModBus>,
    src: Vec<usize>,
    slew: Vec<f32>,
    pulse: Vec<u32>,
    seen: Vec<u32>,
    extra: Option<Box<dyn AudioExtra>>,
}

/// A trigger pulse is high for this long, so even a one-block-per-edge reader sees it.
const PULSE_SECONDS: f32 = 0.02;

impl AudioProcessor for CamProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let frames = buffer.len() / channels.max(1);
        let block_s = frames as f32 / sample_rate.max(1.0);
        // The vision thread updates at most every few tens of milliseconds; glide to each new value over
        // about 15 ms so a stepped control does not zipper.
        let k = (block_s / 0.015).clamp(0.0, 1.0);
        for (i, c) in self.bank.chans.iter().enumerate() {
            let v = match c.spec.kind {
                Kind::Gate | Kind::Threshold => c.val.get(),
                Kind::Trigger => {
                    let f = c.fired.load(Ordering::Relaxed);
                    if f != self.seen[i] {
                        self.seen[i] = f;
                        self.pulse[i] = (PULSE_SECONDS * sample_rate) as u32;
                    }
                    if self.pulse[i] > 0 {
                        self.pulse[i] = self.pulse[i].saturating_sub(frames as u32);
                        1.0
                    } else {
                        0.0
                    }
                }
                _ => {
                    self.slew[i] += (c.val.get() - self.slew[i]) * k;
                    self.slew[i]
                }
            };
            self.modbus.set_source(self.src[i], v);
        }
        if let Some(e) = self.extra.as_mut() {
            e.process(&self.bank, frames, sample_rate);
        }
    }
}
