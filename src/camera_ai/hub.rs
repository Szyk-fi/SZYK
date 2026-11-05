//! The vision service: one capture thread and one analysis thread for the whole process, shared by every
//! camera app (so two apps never fight over the camera and the models are loaded once).
//!
//! Privacy: nothing is captured until an app asks for an analysis AND the camera permission switch is on (a
//! video file needs no permission: it is not a camera). Frames live in memory only: one in flight in the queue,
//! one being analysed, one downscaled copy in the latest result for the preview. They are never written to disk
//! and there is no network code in this module. Turning the permission off or the last app letting go closes
//! the camera within a frame.
//!
//! Real-time safety: nothing here runs on the audio thread. Results reach the audio side through the atomics
//! that the apps' subscribers write (`bank.rs`).

use super::analysis::{Analysis, Analyzer};
use super::frame::Frame;
use super::source::{self, FrameSource};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// An `f32` shared between threads.
pub struct AF32(AtomicU32);
impl AF32 {
    pub fn new(v: f32) -> AF32 {
        AF32(AtomicU32::new(v.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed)
    }
}

pub const RES: [(u32, u32); 3] = [(320, 240), (640, 480), (1280, 720)];
pub const FPS_CHOICES: [u32; 5] = [5, 10, 15, 20, 30];

#[derive(Clone, Debug, PartialEq)]
pub enum SourceSpec {
    Webcam(u32),
    Path(PathBuf),
}

/// The controls a person can change.
pub struct Settings {
    /// The privacy switch: the webcam is never opened while this is false. Off by default, every start.
    pub permitted: AtomicBool,
    /// Analysis frame-rate cap, frames per second.
    pub fps: AtomicU32,
    /// Index into `RES`: what the webcam is asked for, and the largest picture a file source is analysed at.
    pub res: AtomicU32,
    /// Low latency: only the newest frame is kept. Off: every frame is analysed in order (up to 4 queued).
    pub low_latency: AtomicBool,
    /// Flip the picture left to right (a selfie view); the analysis and the preview both see the flipped one.
    pub mirror: AtomicBool,
}

#[derive(Default)]
pub struct Stats {
    pub capture_fps: Af,
    pub analysis_fps: Af,
    /// Milliseconds from the camera handing over a frame to the results being published.
    pub latency_ms: Af,
    pub frame_w: AtomicU32,
    pub frame_h: AtomicU32,
    /// True while the webcam stream is open (the "camera is on" indicator).
    pub camera_on: AtomicBool,
    pub status: Mutex<String>,
    pub source_name: Mutex<String>,
}

pub struct Af(AF32);
impl Default for Af {
    fn default() -> Self {
        Af(AF32::new(0.0))
    }
}
impl Af {
    pub fn get(&self) -> f32 {
        self.0.get()
    }
    pub fn set(&self, v: f32) {
        self.0.set(v)
    }
}

type Sub = Box<dyn FnMut(&Analysis) + Send>;

pub struct Hub {
    pub settings: Settings,
    pub stats: Stats,
    spec: Mutex<(SourceSpec, u64)>,
    want: [AtomicU32; 5],
    queue: Mutex<VecDeque<Frame>>,
    queue_cv: Condvar,
    wake: (Mutex<()>, Condvar),
    result: Mutex<Arc<Analysis>>,
    subs: Mutex<Vec<(u64, Sub)>>,
    next_sub: AtomicU64,
    stop: AtomicBool,
    started: Mutex<bool>,
    epoch: Instant,
    /// Bumped when the source changes so the analysis side clears its trackers.
    generation: AtomicU64,
}

static GLOBAL: OnceLock<Arc<Hub>> = OnceLock::new();

/// The process-wide hub the apps share.
pub fn global() -> Arc<Hub> {
    Arc::clone(GLOBAL.get_or_init(Hub::new))
}

/// Holds an analysis wanted; dropping it lets go.
pub struct WantGuard {
    hub: Arc<Hub>,
    mask: u32,
}

impl Drop for WantGuard {
    fn drop(&mut self) {
        for (i, c) in self.hub.want.iter().enumerate() {
            if self.mask & (1 << i) != 0 {
                c.fetch_sub(1, Ordering::SeqCst);
            }
        }
        self.hub.poke();
    }
}

impl Hub {
    pub fn new() -> Arc<Hub> {
        Arc::new(Hub {
            settings: Settings { permitted: AtomicBool::new(false), fps: AtomicU32::new(15), res: AtomicU32::new(1), low_latency: AtomicBool::new(true), mirror: AtomicBool::new(true) },
            stats: Stats::default(),
            spec: Mutex::new((SourceSpec::Webcam(0), 0)),
            want: Default::default(),
            queue: Mutex::new(VecDeque::new()),
            queue_cv: Condvar::new(),
            wake: (Mutex::new(()), Condvar::new()),
            result: Mutex::new(Arc::new(Analysis::default())),
            subs: Mutex::new(Vec::new()),
            next_sub: AtomicU64::new(1),
            stop: AtomicBool::new(false),
            started: Mutex::new(false),
            epoch: Instant::now(),
            generation: AtomicU64::new(0),
        })
    }

    /// The analyses some app is running now, as `W_*` bits.
    pub fn wanted(&self) -> u32 {
        self.want.iter().enumerate().fold(0, |m, (i, c)| if c.load(Ordering::SeqCst) > 0 { m | (1 << i) } else { m })
    }

    pub fn want(self: &Arc<Self>, mask: u32) -> WantGuard {
        for (i, c) in self.want.iter().enumerate() {
            if mask & (1 << i) != 0 {
                c.fetch_add(1, Ordering::SeqCst);
            }
        }
        self.ensure_threads();
        self.poke();
        WantGuard { hub: Arc::clone(self), mask }
    }

    pub fn source(&self) -> SourceSpec {
        self.spec.lock().unwrap().0.clone()
    }

    pub fn set_source(self: &Arc<Self>, s: SourceSpec) {
        {
            let mut g = self.spec.lock().unwrap();
            if g.0 == s {
                return;
            }
            *g = (s, g.1 + 1);
        }
        self.poke();
    }

    /// A webcam must have the permission switch on; a file never needs it.
    fn active(&self) -> bool {
        self.wanted() != 0 && (self.settings.permitted.load(Ordering::SeqCst) || matches!(self.spec.lock().unwrap().0, SourceSpec::Path(_)))
    }

    pub fn set_permitted(&self, on: bool) {
        self.settings.permitted.store(on, Ordering::SeqCst);
        self.poke();
    }

    fn poke(&self) {
        let _g = self.wake.0.lock().unwrap();
        self.wake.1.notify_all();
        self.queue_cv.notify_all();
    }

    pub fn latest(&self) -> Arc<Analysis> {
        Arc::clone(&self.result.lock().unwrap())
    }

    pub fn subscribe(&self, f: impl FnMut(&Analysis) + Send + 'static) -> u64 {
        let id = self.next_sub.fetch_add(1, Ordering::SeqCst);
        self.subs.lock().unwrap().push((id, Box::new(f)));
        id
    }

    pub fn unsubscribe(&self, id: u64) {
        self.subs.lock().unwrap().retain(|s| s.0 != id);
    }

    pub fn status(&self) -> String {
        self.stats.status.lock().unwrap().clone()
    }

    pub fn camera_on(&self) -> bool {
        self.stats.camera_on.load(Ordering::SeqCst)
    }

    /// Stops both threads (tests, and nothing else: the global hub lives as long as the process).
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.poke();
    }

    fn publish(&self, a: Analysis) {
        let a = Arc::new(a);
        *self.result.lock().unwrap() = Arc::clone(&a);
        for (_, s) in self.subs.lock().unwrap().iter_mut() {
            s(&a);
        }
    }

    pub fn ensure_threads(self: &Arc<Self>) {
        let mut st = self.started.lock().unwrap();
        if *st {
            return;
        }
        *st = true;
        let h = Arc::clone(self);
        std::thread::Builder::new().name("camera-capture".into()).spawn(move || h.capture_loop()).ok();
        let h = Arc::clone(self);
        std::thread::Builder::new().name("camera-vision".into()).spawn(move || h.vision_loop()).ok();
    }

    fn set_status(&self, s: &str) {
        *self.stats.status.lock().unwrap() = s.to_string();
    }

    fn park(&self, ms: u64) {
        let g = self.wake.0.lock().unwrap();
        let _ = self.wake.1.wait_timeout(g, Duration::from_millis(ms));
    }

    fn open_source(&self, spec: &SourceSpec) -> Result<Box<dyn FrameSource>, String> {
        match spec {
            SourceSpec::Path(p) => source::open_path(p),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            SourceSpec::Webcam(i) => {
                self.set_status("waiting for the camera permission");
                if !source::camera_permission(30) {
                    return Err("camera permission refused: allow it in System Settings, Privacy, Camera".into());
                }
                let (w, h) = RES[(self.settings.res.load(Ordering::SeqCst) as usize).min(RES.len() - 1)];
                let cam = source::Webcam::open(*i, w, h, 30)?;
                Ok(Box::new(cam))
            }
            #[cfg(not(any(target_os = "macos", target_os = "linux")))]
            SourceSpec::Webcam(_) => Err("no camera support on this platform".into()),
        }
    }

    fn capture_loop(self: Arc<Self>) {
        let mut src: Option<Box<dyn FrameSource>> = None;
        let mut opened: Option<(u64, u32, bool)> = None; // generation, resolution, is webcam
        let mut next_due = Instant::now();
        let mut fps_ema = 0.0f32;
        let mut last = Instant::now();
        while !self.stop.load(Ordering::SeqCst) {
            if !self.active() {
                if src.take().is_some() {
                    self.stats.camera_on.store(false, Ordering::SeqCst);
                    self.set_status("off");
                    self.stats.capture_fps.set(0.0);
                }
                opened = None;
                self.park(200);
                continue;
            }
            let (spec, gen) = self.spec.lock().unwrap().clone();
            let res = self.settings.res.load(Ordering::SeqCst);
            let webcam = matches!(spec, SourceSpec::Webcam(_));
            let stale = match opened {
                Some((g, r, _)) => g != gen || (webcam && r != res),
                None => true,
            };
            if stale {
                src = None;
                self.stats.camera_on.store(false, Ordering::SeqCst);
                match self.open_source(&spec) {
                    Ok(s) => {
                        *self.stats.source_name.lock().unwrap() = s.describe();
                        self.set_status("running");
                        self.stats.camera_on.store(webcam, Ordering::SeqCst);
                        src = Some(s);
                        opened = Some((gen, res, webcam));
                        self.generation.fetch_add(1, Ordering::SeqCst);
                        next_due = Instant::now();
                    }
                    Err(e) => {
                        self.set_status(&e);
                        if webcam && e.contains("permission") {
                            self.settings.permitted.store(false, Ordering::SeqCst);
                        }
                        opened = None;
                        self.park(1000);
                        continue;
                    }
                }
            }
            let Some(s) = src.as_mut() else { continue };
            match s.next() {
                Ok(mut f) => {
                    if self.settings.mirror.load(Ordering::SeqCst) {
                        mirror(&mut f);
                    }
                    if let Some(fps) = s.nominal_fps() {
                        // A file plays at its own rate.
                        next_due += Duration::from_secs_f32(1.0 / fps.max(1.0));
                        let now = Instant::now();
                        if next_due > now {
                            std::thread::sleep(next_due - now);
                        } else if now - next_due > Duration::from_millis(500) {
                            next_due = now;
                        }
                        f.captured = Instant::now();
                    }
                    let now = Instant::now();
                    let dt = (now - last).as_secs_f32().max(1e-4);
                    last = now;
                    fps_ema += (1.0 / dt - fps_ema) * 0.1;
                    self.stats.capture_fps.set(fps_ema);
                    self.stats.frame_w.store(f.w as u32, Ordering::Relaxed);
                    self.stats.frame_h.store(f.h as u32, Ordering::Relaxed);
                    let mut q = self.queue.lock().unwrap();
                    if self.settings.low_latency.load(Ordering::SeqCst) {
                        q.clear();
                    } else if q.len() >= 4 {
                        q.pop_front();
                    }
                    q.push_back(f);
                    drop(q);
                    self.queue_cv.notify_all();
                }
                Err(e) => {
                    self.set_status(&e);
                    src = None;
                    opened = None;
                    self.stats.camera_on.store(false, Ordering::SeqCst);
                    self.park(500);
                }
            }
        }
        self.stats.camera_on.store(false, Ordering::SeqCst);
    }

    fn vision_loop(self: Arc<Self>) {
        let mut analyzer = Analyzer::new();
        let mut gen_seen = 0u64;
        let mut last_start = Instant::now() - Duration::from_secs(1);
        let mut fps_ema = 0.0f32;
        let mut lat_ema = 0.0f32;
        let mut idle_published = true;
        let mut prev_start = Instant::now();
        while !self.stop.load(Ordering::SeqCst) {
            if !self.active() {
                self.queue.lock().unwrap().clear();
                if !idle_published {
                    // Everything goes to zero once, so no output stays stuck on the last picture.
                    self.publish(Analysis { active: false, ..Default::default() });
                    idle_published = true;
                    self.stats.analysis_fps.set(0.0);
                    analyzer.reset();
                }
                self.park(200);
                continue;
            }
            let g = self.generation.load(Ordering::SeqCst);
            if g != gen_seen {
                gen_seen = g;
                analyzer.reset();
            }
            let interval = Duration::from_secs_f32(1.0 / self.settings.fps.load(Ordering::SeqCst).max(1) as f32);
            let since = last_start.elapsed();
            if since < interval {
                std::thread::sleep(interval - since);
            }
            let frame = {
                let mut q = self.queue.lock().unwrap();
                if q.is_empty() {
                    let (g, _) = self.queue_cv.wait_timeout(q, Duration::from_millis(100)).unwrap();
                    q = g;
                }
                q.pop_front()
            };
            let Some(frame) = frame else { continue };
            last_start = Instant::now();
            let (max_w, _) = RES[(self.settings.res.load(Ordering::SeqCst) as usize).min(RES.len() - 1)];
            let frame = if frame.w > max_w as usize { frame.downscale(max_w as usize, frame.h * max_w as usize / frame.w) } else { frame };
            let t = frame.captured.duration_since(self.epoch).as_secs_f64();
            let a = analyzer.analyze(&frame, self.wanted(), t, 320);
            let now = Instant::now();
            let lat = (now - frame.captured).as_secs_f32() * 1000.0;
            lat_ema = if lat_ema == 0.0 { lat } else { lat_ema + (lat - lat_ema) * 0.2 };
            self.stats.latency_ms.set(lat_ema);
            let step = (last_start - prev_start).as_secs_f32().max(1e-4);
            prev_start = last_start;
            fps_ema += (1.0 / step - fps_ema) * 0.2;
            self.stats.analysis_fps.set(fps_ema);
            idle_published = false;
            self.publish(a);
        }
    }
}

/// Flips a frame left to right in place.
pub fn mirror(f: &mut Frame) {
    let (w, h) = (f.w, f.h);
    for y in 0..h {
        let row = &mut f.rgb[y * w * 3..(y + 1) * w * 3];
        for x in 0..w / 2 {
            for c in 0..3 {
                row.swap(x * 3 + c, (w - 1 - x) * 3 + c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_flips_columns() {
        let mut f = Frame::new(3, 1, vec![1, 1, 1, 2, 2, 2, 3, 3, 3]);
        mirror(&mut f);
        assert_eq!(f.rgb, vec![3, 3, 3, 2, 2, 2, 1, 1, 1]);
    }

    #[test]
    fn nothing_runs_until_an_app_wants_an_analysis_and_the_camera_switch_is_on() {
        let hub = Hub::new();
        assert!(!hub.active() && hub.wanted() == 0);
        let g = hub.want(super::super::analysis::W_HANDS);
        assert_eq!(hub.wanted(), super::super::analysis::W_HANDS);
        assert!(!hub.active(), "a webcam needs the permission switch");
        hub.set_permitted(true);
        assert!(hub.active());
        hub.set_permitted(false);
        drop(g);
        assert_eq!(hub.wanted(), 0);
        hub.shutdown();
    }
}
