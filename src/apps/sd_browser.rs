//! The device's SD card, as three apps that share this one browser:
//!
//!   Files     the whole card, folder by folder
//!   Samples   the card's `samples/` folder (WAV files audition on the spot)
//!   Projects  the card's `projects/` folder (F3 makes a new project folder)
//!
//! On the real device the card is mounted and this is its root. In the
//! simulator the "card" is the `sd/` folder next to the source (or whatever
//! `PORTAMAX_SD_DIR` points at), laid out exactly like a card: `samples/` and
//! `projects/` are created on first use, and a fresh simulator card gets
//! `samples/` linked to the repository's own sample pack so there is
//! something to browse.
//!
//! You cannot climb out of a browser's root: Samples ends at `samples/`.
//!
//! Controls: up/down moves, right (or press) opens a folder or auditions a
//! WAV, left goes up a folder.
//!
//! This is a helper module (it has no `create`); `files.rs`, `samples.rs`
//! and `projects.rs` are the apps.
use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_8X16};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Longest clip an audition will load, in seconds of audio.
const MAX_SECONDS: usize = 120;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Flavor {
    Files,
    Samples,
    Projects,
}

impl Flavor {
    fn title(self) -> &'static str {
        match self {
            Flavor::Files => "Files",
            Flavor::Samples => "Samples",
            Flavor::Projects => "Projects",
        }
    }
    fn folder(self) -> Option<&'static str> {
        match self {
            Flavor::Files => None,
            Flavor::Samples => Some("samples"),
            Flavor::Projects => Some("projects"),
        }
    }
    fn plays(self) -> bool {
        self != Flavor::Projects
    }
}

/// The card's root folder.
pub fn sd_root() -> PathBuf {
    std::env::var_os("PORTAMAX_SD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("sd"))
}

/// Makes sure the card has its `samples/` and `projects/` folders.
pub fn ensure_layout(root: &Path) {
    let _ = std::fs::create_dir_all(root);
    let samples = root.join("samples");
    if !samples.exists() {
        // A fresh simulator card: link the repository's sample pack so the
        // browser has something in it. A real card is never touched here.
        let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples");
        #[cfg(unix)]
        let linked = pack.is_dir() && std::os::unix::fs::symlink(&pack, &samples).is_ok();
        #[cfg(not(unix))]
        let linked = false;
        if !linked {
            let _ = std::fs::create_dir_all(&samples);
        }
    }
    let _ = std::fs::create_dir_all(root.join("projects"));
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
}

/// A folder view that cannot leave its root.
pub struct Browser {
    pub root: PathBuf,
    pub cwd: PathBuf,
    pub entries: Vec<Entry>,
}

impl Browser {
    pub fn new(root: PathBuf) -> Self {
        let mut b = Browser { cwd: root.clone(), root, entries: Vec::new() };
        b.refresh();
        b
    }

    pub fn refresh(&mut self) {
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.cwd) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                // `metadata` follows links, so a linked folder browses like any other.
                let Ok(meta) = std::fs::metadata(e.path()) else { continue };
                let entry = Entry { name, dir: meta.is_dir(), size: meta.len() };
                if entry.dir { dirs.push(entry) } else { files.push(entry) }
            }
        }
        let key = |e: &Entry| e.name.to_lowercase();
        dirs.sort_by_key(key);
        files.sort_by_key(key);
        self.entries = dirs.into_iter().chain(files).collect();
    }

    pub fn at_root(&self) -> bool {
        self.cwd == self.root
    }

    pub fn up(&mut self) -> bool {
        if self.at_root() {
            return false;
        }
        if let Some(p) = self.cwd.parent() {
            self.cwd = p.to_path_buf();
        }
        self.refresh();
        true
    }

    pub fn enter(&mut self, name: &str) {
        let p = self.cwd.join(name);
        if p.is_dir() {
            self.cwd = p;
            self.refresh();
        }
    }

    /// Where we are, from the card's point of view: `SD/samples/Kits`.
    pub fn path_label(&self, base: &Path) -> String {
        let rel = self.cwd.strip_prefix(base).unwrap_or(&self.cwd);
        let mut s = String::from("SD");
        for part in rel.components() {
            s.push('/');
            s.push_str(&part.as_os_str().to_string_lossy());
        }
        s
    }

    /// The next free `Project NNN` name inside the current folder.
    pub fn new_folder(&mut self, prefix: &str) -> Option<String> {
        for n in 1..1000 {
            let name = format!("{prefix} {n:03}");
            let p = self.cwd.join(&name);
            if !p.exists() {
                std::fs::create_dir(&p).ok()?;
                self.refresh();
                return Some(name);
            }
        }
        None
    }
}

pub fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    }
}

fn is_wav(name: &str) -> bool {
    name.to_lowercase().ends_with(".wav")
}

// ----------------------------------------------------------------- audition

struct Clip {
    /// Interleaved stereo.
    data: Vec<f32>,
    rate: f32,
}

#[derive(Default)]
struct Shared {
    pending: Mutex<Option<Clip>>,
    /// Bumped for every request, so a slow load that was overtaken is dropped.
    request: AtomicU32,
    stop: AtomicBool,
    playing: AtomicBool,
    loading: AtomicBool,
}

fn load_clip(path: &Path) -> Option<Clip> {
    let mut reader = hound::WavReader::open(path).ok()?;
    let spec = reader.spec();
    let ch = spec.channels.max(1) as usize;
    let cap = MAX_SECONDS * spec.sample_rate as usize * ch;
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().take(cap).filter_map(Result::ok).collect(),
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample.max(1) - 1)) as f32;
            reader.samples::<i32>().take(cap).filter_map(Result::ok).map(|s| s as f32 * scale).collect()
        }
    };
    let mut data = Vec::with_capacity(samples.len() / ch * 2);
    for frame in samples.chunks_exact(ch) {
        let l = frame[0];
        let r = if ch > 1 { frame[1] } else { frame[0] };
        data.push(l);
        data.push(r);
    }
    (!data.is_empty()).then_some(Clip { data, rate: spec.sample_rate as f32 })
}

struct Player {
    shared: Arc<Shared>,
    clip: Option<Clip>,
    pos: f64,
}

impl AudioProcessor for Player {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        // Never wait on the UI thread: if it holds the slot right now, pick the clip up next time.
        if let Ok(mut slot) = self.shared.pending.try_lock() {
            if let Some(c) = slot.take() {
                self.clip = Some(c);
                self.pos = 0.0;
            }
        }
        if self.shared.stop.swap(false, Ordering::Relaxed) {
            self.clip = None;
        }
        buffer.fill(0.0);
        let Some(clip) = self.clip.as_ref() else {
            self.shared.playing.store(false, Ordering::Relaxed);
            return;
        };
        let step = (clip.rate / sample_rate) as f64;
        let frames = clip.data.len() / 2;
        let mut done = false;
        for f in 0..buffer.len() / ch {
            let i = self.pos as usize;
            if i + 1 >= frames {
                done = true;
                break;
            }
            let t = (self.pos - i as f64) as f32;
            let l = clip.data[i * 2] * (1.0 - t) + clip.data[(i + 1) * 2] * t;
            let r = clip.data[i * 2 + 1] * (1.0 - t) + clip.data[(i + 1) * 2 + 1] * t;
            buffer[f * ch] = l * 0.8;
            if ch > 1 {
                buffer[f * ch + 1] = r * 0.8;
            }
            self.pos += step;
        }
        if done {
            self.clip = None;
        }
        self.shared.playing.store(self.clip.is_some(), Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------- app

pub struct SdApp {
    flavor: Flavor,
    browser: Browser,
    /// What the path label is measured from (the card root).
    base: PathBuf,
    list: ParamList,
    nav_speed: Arc<crate::util::AtomicF32>,
    shared: Arc<Shared>,
    /// The file being auditioned, for the "playing" mark.
    current: Option<PathBuf>,
    note: String,
    /// An app to jump to, taken once by the shell (a game file opens in Retro).
    jump: Option<String>,
}

impl SdApp {
    pub fn new(flavor: Flavor, nav_speed: Arc<crate::util::AtomicF32>) -> Self {
        let base = sd_root();
        ensure_layout(&base);
        let root = match flavor.folder() {
            Some(f) => base.join(f),
            None => base.clone(),
        };
        let _ = std::fs::create_dir_all(&root);
        let mut list = ParamList::new();
        list.selected = 1;
        SdApp { flavor, browser: Browser::new(root), base, list, nav_speed, shared: Arc::new(Shared::default()), current: None, note: String::new(), jump: None }
    }

    /// Row 0 is the path; then ".." when below the root; then the entries.
    fn len(&self) -> usize {
        1 + usize::from(!self.browser.at_root()) + self.browser.entries.len().max(1)
    }

    fn entry_at(&self, row: usize) -> Option<&Entry> {
        let up = usize::from(!self.browser.at_root());
        row.checked_sub(1 + up).and_then(|i| self.browser.entries.get(i))
    }

    fn is_up_row(&self, row: usize) -> bool {
        !self.browser.at_root() && row == 1
    }

    fn stop(&mut self) {
        self.shared.request.fetch_add(1, Ordering::Relaxed);
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.playing.store(false, Ordering::Relaxed);
        self.shared.loading.store(false, Ordering::Relaxed);
        self.current = None;
    }

    fn audition(&mut self, path: PathBuf) {
        let id = self.shared.request.fetch_add(1, Ordering::Relaxed) + 1;
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.loading.store(true, Ordering::Relaxed);
        self.current = Some(path.clone());
        let shared = Arc::clone(&self.shared);
        std::thread::spawn(move || {
            let clip = load_clip(&path);
            if shared.request.load(Ordering::Relaxed) == id {
                if let Some(c) = clip {
                    // The stop flag raised above must not eat this clip.
                    shared.stop.store(false, Ordering::Relaxed);
                    *shared.pending.lock().unwrap() = Some(c);
                }
                shared.loading.store(false, Ordering::Relaxed);
            }
        });
    }

    fn open(&mut self, row: usize) {
        if self.is_up_row(row) {
            self.stop();
            self.browser.up();
            self.list.selected = 1;
            return;
        }
        let Some(e) = self.entry_at(row).cloned() else { return };
        if e.dir {
            self.stop();
            self.browser.enter(&e.name);
            self.list.selected = 1;
            self.note.clear();
        } else if self.flavor.plays() && is_wav(&e.name) {
            let p = self.browser.cwd.join(&e.name);
            if self.current.as_deref() == Some(p.as_path()) && (self.shared.playing.load(Ordering::Relaxed) || self.shared.loading.load(Ordering::Relaxed)) {
                self.stop();
            } else {
                self.audition(p);
            }
        } else if self.flavor == Flavor::Files && crate::apps::retro::request_rom(&self.browser.cwd.join(&e.name)) {
            self.note = format!("{} opens in Retro", e.name);
            self.jump = Some("Retro".into());
        } else {
            self.note = format!("{} · {}", e.name, human_size(e.size));
        }
    }
}

impl App for SdApp {
    fn take_jump(&mut self) -> Option<String> {
        self.jump.take()
    }

    fn needs_background_audio(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed)
    }

    fn running(&self) -> Option<bool> {
        match self.flavor {
            Flavor::Projects => Some(false),
            _ => Some(self.shared.playing.load(Ordering::Relaxed)),
        }
    }

    fn transport_action(&self) -> Option<&'static str> {
        match self.flavor {
            Flavor::Projects => Some("NEW"),
            _ => self.shared.playing.load(Ordering::Relaxed).then_some("STOP"),
        }
    }

    fn toggle_running(&mut self) {
        match self.flavor {
            Flavor::Projects => {
                if self.browser.at_root() {
                    if let Some(name) = self.browser.new_folder("Project") {
                        self.note = format!("created {name}");
                        let idx = self.browser.entries.iter().position(|e| e.name == name).unwrap_or(0);
                        self.list.selected = 1 + idx;
                    }
                }
            }
            _ => self.stop(),
        }
    }

    fn hint(&self) -> String {
        match self.flavor {
            Flavor::Projects => "\u{2191}\u{2193} BROWSE \u{B7} \u{25B6} OPEN \u{B7} \u{25C0} BACK".into(),
            Flavor::Samples => "\u{2191}\u{2193} BROWSE \u{B7} \u{25B6} OPEN / PLAY \u{B7} \u{25C0} BACK".into(),
            Flavor::Files => "\u{2191}\u{2193} BROWSE \u{B7} \u{25B6} OPEN \u{B7} \u{25C0} BACK".into(),
        }
    }

    fn on_enter(&mut self) {
        self.browser.refresh();
        self.list.selected = self.list.selected.clamp(1, self.len().saturating_sub(1).max(1));
    }

    fn on_exit(&mut self) {
        self.stop();
    }

    fn tick(&mut self, input: &Input) {
        let len = self.len();
        self.list.navigate_input(input, len, self.nav_speed.get() as i32);
        // Row 0 is the path header: never rest on it. One step up from the first row wraps to the last; a bigger jump
        // (a touch on the scroll rail or the page strip, which ends on row 0) lands on the first row instead.
        if self.list.selected == 0 {
            self.list.selected = if input.navigation_steps == -1 || input.knob1 < 0 { len.saturating_sub(1).max(1) } else { 1 };
        }
        self.list.selected = self.list.selected.min(len.saturating_sub(1));
        if input.nav_x < 0 {
            self.stop();
            if self.browser.up() {
                self.list.selected = 1;
            }
        } else if input.nav_x > 0 || input.nav_select || input.knob2_press {
            self.open(self.list.selected);
        }
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.flavor.plays().then(|| Box::new(Player { shared: Arc::clone(&self.shared), clip: None, pos: 0.0 }) as Box<dyn AudioProcessor>)
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut rows = vec![(self.browser.path_label(&self.base), String::new(), true)];
        if !self.browser.at_root() {
            rows.push(("..".to_string(), "UP A FOLDER".to_string(), false));
        }
        let playing = self.shared.playing.load(Ordering::Relaxed);
        let loading = self.shared.loading.load(Ordering::Relaxed);
        for e in &self.browser.entries {
            let p = self.browser.cwd.join(&e.name);
            let current = self.current.as_deref() == Some(p.as_path());
            let value = if e.dir {
                "FOLDER".to_string()
            } else if current && loading {
                "LOADING".to_string()
            } else if current && playing {
                "\u{25B6} PLAYING".to_string()
            } else if self.flavor.plays() && is_wav(&e.name) {
                format!("WAV \u{B7} {}", human_size(e.size))
            } else {
                human_size(e.size)
            };
            rows.push((if e.dir { format!("{}/", e.name) } else { e.name.clone() }, value, false));
        }
        if self.browser.entries.is_empty() {
            let (name, value) = match self.flavor {
                Flavor::Projects => ("No projects yet", "F3 MAKES ONE"),
                _ => ("Empty folder", ""),
            };
            rows.push((name.to_string(), value.to_string(), false));
        }
        rows
    }

    fn slint_selected(&self) -> usize {
        self.list.selected
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        const BG: Rgb565 = Rgb565::new(1, 2, 2);
        const INK: Rgb565 = Rgb565::new(29, 58, 29);
        const DIM: Rgb565 = Rgb565::new(14, 28, 14);
        const ACCENT: Rgb565 = Rgb565::new(31, 40, 4);
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new(self.flavor.title(), Point::new(20, 30), MonoTextStyle::new(&SPLEEN_16X32, INK)).draw(fb).ok();
        Text::new(&self.browser.path_label(&self.base), Point::new(20, 54), MonoTextStyle::new(&SPLEEN_8X16, DIM)).draw(fb).ok();
        let rows = self.slint_rows();
        let visible = ((HEIGHT as i32 - 80) / 20).max(1) as usize;
        let (start, end) = self.list.centered_scroll_window(visible, rows.len());
        for (n, i) in (start..end).enumerate() {
            let (name, value, group) = &rows[i];
            if *group {
                continue;
            }
            let col = if i == self.list.selected { ACCENT } else { INK };
            let y = 80 + n as i32 * 20;
            Text::new(name, Point::new(20, y), MonoTextStyle::new(&SPLEEN_8X16, col)).draw(fb).ok();
            Text::new(value, Point::new(WIDTH as i32 - 20 - value.chars().count() as i32 * 8, y), MonoTextStyle::new(&SPLEEN_8X16, DIM)).draw(fb).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("portamax-sd-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn folders_come_first_and_the_root_cannot_be_left() {
        let root = scratch("nav");
        std::fs::create_dir(root.join("zeta")).unwrap();
        std::fs::write(root.join("alpha.wav"), b"x").unwrap();
        std::fs::write(root.join(".hidden"), b"x").unwrap();
        let mut b = Browser::new(root.clone());
        assert_eq!(b.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["zeta", "alpha.wav"]);
        assert!(!b.up(), "the root has nothing above it");
        b.enter("zeta");
        assert!(!b.at_root());
        assert!(b.up());
        assert!(b.at_root());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn projects_are_numbered_and_never_overwrite() {
        let root = scratch("proj");
        let mut b = Browser::new(root.clone());
        assert_eq!(b.new_folder("Project").unwrap(), "Project 001");
        assert_eq!(b.new_folder("Project").unwrap(), "Project 002");
        assert_eq!(b.entries.len(), 2);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn path_label_reads_like_the_card() {
        let root = scratch("label");
        std::fs::create_dir_all(root.join("samples/Kits")).unwrap();
        let mut b = Browser::new(root.join("samples"));
        b.enter("Kits");
        assert_eq!(b.path_label(&root), "SD/samples/Kits");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_wav_loads_as_stereo_and_plays_to_its_end() {
        let root = scratch("wav");
        let path = root.join("tone.wav");
        let spec = hound::WavSpec { channels: 1, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..4800 {
            w.write_sample((((i as f32) * 0.1).sin() * 16000.0) as i16).unwrap();
        }
        w.finalize().unwrap();
        let clip = load_clip(&path).expect("loads");
        assert_eq!(clip.data.len(), 9600);
        let shared = Arc::new(Shared::default());
        *shared.pending.lock().unwrap() = Some(clip);
        let mut p = Player { shared: Arc::clone(&shared), clip: None, pos: 0.0 };
        let mut buf = vec![0.0f32; 2 * 2400];
        p.process(&mut buf, 2, 48_000.0);
        assert!(buf.iter().any(|v| v.abs() > 0.01), "sound came out");
        assert!(shared.playing.load(Ordering::Relaxed));
        p.process(&mut buf, 2, 48_000.0);
        p.process(&mut buf, 2, 48_000.0);
        assert!(!shared.playing.load(Ordering::Relaxed), "it ends on its own");
        assert!(buf.iter().all(|v| *v == 0.0), "and goes quiet");
        let _ = std::fs::remove_dir_all(root);
    }
}
