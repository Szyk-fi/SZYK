//! The recorder: the audio thread pushes frames of (master L, master R, seven channel stems) into a lock-free ring, a
//! writer thread turns them into 24-bit WAV files at the device's rate (one master and one mono file per live
//! channel), and when the take ends the markers go into the files as a `cue ` + `LIST adtl` chunk pair (what editors
//! such as Audacity, Reaper and Hindenburg read) and into two text sidecars.

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::Arc;

pub const TRACKS: usize = 9; // master L, master R, then the seven channels
pub const TRACK_NAMES: [&str; 8] = ["master", "mic1", "mic2", "mic3", "mic4", "call", "music", "pads"];
const RING_FRAMES: usize = 1 << 17;

/// A single-producer single-consumer ring of frames of `TRACKS` samples (stored as bits so it needs no unsafe code).
pub struct Ring {
    buf: Vec<AtomicU32>,
    head: AtomicUsize,
    tail: AtomicUsize,
    pub dropped: AtomicU64,
}

impl Ring {
    pub fn new() -> Ring {
        Ring { buf: (0..RING_FRAMES * TRACKS).map(|_| AtomicU32::new(0)).collect(), head: AtomicUsize::new(0), tail: AtomicUsize::new(0), dropped: AtomicU64::new(0) }
    }

    /// From the audio thread: never waits. A full ring drops the frame and counts it.
    #[inline]
    pub fn push(&self, f: &[f32; TRACKS]) {
        let h = self.head.load(Relaxed);
        let t = self.tail.load(Acquire);
        if h.wrapping_sub(t) >= RING_FRAMES {
            self.dropped.fetch_add(1, Relaxed);
            return;
        }
        let at = (h % RING_FRAMES) * TRACKS;
        for (k, v) in f.iter().enumerate() {
            self.buf[at + k].store(v.to_bits(), Relaxed);
        }
        self.head.store(h.wrapping_add(1), Release);
    }

    fn pop(&self, out: &mut [f32; TRACKS]) -> bool {
        let t = self.tail.load(Relaxed);
        if t == self.head.load(Acquire) {
            return false;
        }
        let at = (t % RING_FRAMES) * TRACKS;
        for (k, o) in out.iter_mut().enumerate() {
            *o = f32::from_bits(self.buf[at + k].load(Relaxed));
        }
        self.tail.store(t.wrapping_add(1), Release);
        true
    }
}

impl Default for Ring {
    fn default() -> Self {
        Ring::new()
    }
}

/// What a finished take is.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeInfo {
    pub dir: PathBuf,
    pub frames: u64,
    pub rate: u32,
    pub files: Vec<PathBuf>,
    pub markers: Vec<f64>,
    pub dropped: u64,
}

pub struct Recorder {
    pub ring: Arc<Ring>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<(u64, Vec<PathBuf>)>>,
    dir: PathBuf,
    rate: u32,
}

type Wav = hound::WavWriter<BufWriter<File>>;

fn writer_for(path: &Path, channels: u16, rate: u32) -> Option<Wav> {
    let spec = hound::WavSpec { channels, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    hound::WavWriter::create(path, spec).ok()
}

#[inline]
fn to_i24(x: f32) -> i32 {
    (x.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32
}

/// What the writer thread does with the frames the ring hands it: it drops the first `skip_master` frames of the master
/// and the first `skip_stem` frames of the stems (the time the signal needs to come through the strips, so that file
/// sample 0 is the input at the instant REC was pressed, see `engine::path_latency`), and holds the stems back by the
/// difference so that every file in the take ends at the same sample.
struct Sink {
    master: Wav,
    stems: Vec<(usize, Wav)>,
    seen: u64,
    skip_master: u64,
    skip_stem: u64,
    hold: std::collections::VecDeque<[f32; TRACKS]>,
    lag: usize,
    written: u64,
}

impl Sink {
    fn push(&mut self, f: &[f32; TRACKS]) {
        let i = self.seen;
        self.seen += 1;
        if i >= self.skip_master {
            let _ = self.master.write_sample(to_i24(f[0]));
            let _ = self.master.write_sample(to_i24(f[1]));
            self.written += 1;
        }
        if i >= self.skip_stem {
            self.hold.push_back(*f);
            if self.hold.len() > self.lag {
                if let Some(g) = self.hold.pop_front() {
                    for (k, w) in self.stems.iter_mut() {
                        let _ = w.write_sample(to_i24(g[*k]));
                    }
                }
            }
        }
    }
}

impl Recorder {
    /// Opens the files and starts the writer. `live` says which channels get a stem file. The files are written as the
    /// ring delivers them (see `start_aligned` for the take that lines up with real time).
    pub fn start(dir: &Path, rate: u32, live: [bool; 7], names: &[String]) -> Option<Recorder> {
        Recorder::start_aligned(dir, rate, live, names, 0, 0)
    }

    /// Like `start`, with the latency taken out: the first `skip_stem` frames of every stem and the first `skip_master`
    /// of the master are not written (`skip_master >= skip_stem`; both come from `engine::path_latency`). The files are
    /// then as long as the master and an impulse that went in `t` frames after REC is at sample `t` of every file.
    pub fn start_aligned(dir: &Path, rate: u32, live: [bool; 7], names: &[String], skip_stem: usize, skip_master: usize) -> Option<Recorder> {
        std::fs::create_dir_all(dir).ok()?;
        let ring = Arc::new(Ring::new());
        let stop = Arc::new(AtomicBool::new(false));
        let master = writer_for(&dir.join("master.wav"), 2, rate)?;
        let mut stems: Vec<(usize, Wav)> = Vec::new();
        let mut files = vec![dir.join("master.wav")];
        let mut used: Vec<String> = vec!["master".to_string()];
        for (c, on) in live.iter().enumerate() {
            if *on {
                let mut stem = file_stem(names.get(c).map(|s| s.as_str()).unwrap_or(""), TRACK_NAMES[1 + c]);
                if used.contains(&stem) {
                    stem = format!("{}-{}", stem, c + 1);
                }
                used.push(stem.clone());
                let p = dir.join(format!("{stem}.wav"));
                if let Some(w) = writer_for(&p, 1, rate) {
                    stems.push((2 + c, w));
                    files.push(p);
                }
            }
        }
        let skip_master = skip_master.max(skip_stem);
        let mut sink = Sink { master, stems, seen: 0, skip_master: skip_master as u64, skip_stem: skip_stem as u64, hold: std::collections::VecDeque::with_capacity(skip_master - skip_stem + 2), lag: skip_master - skip_stem, written: 0 };
        let (r2, s2) = (Arc::clone(&ring), Arc::clone(&stop));
        let worker = std::thread::Builder::new()
            .name("podcast-writer".into())
            .spawn(move || {
                let mut f = [0.0f32; TRACKS];
                loop {
                    let mut n = 0;
                    while n < 20_000 && r2.pop(&mut f) {
                        sink.push(&f);
                        n += 1;
                    }
                    if n == 0 {
                        if s2.load(Acquire) {
                            // the stop flag came after the last push, so one more look finds nothing left
                            if !r2.pop(&mut f) {
                                break;
                            }
                            sink.push(&f);
                        } else {
                            std::thread::sleep(std::time::Duration::from_millis(4));
                        }
                    }
                }
                let frames = sink.written;
                let _ = sink.master.finalize();
                for (_, w) in sink.stems {
                    let _ = w.finalize();
                }
                (frames, files)
            })
            .ok()?;
        Some(Recorder { ring, stop, worker: Some(worker), dir: dir.to_path_buf(), rate })
    }

    /// Ends the take: waits for the writer, then writes the markers (seconds from the start of the take).
    pub fn finish(mut self, markers: &[f64], names: &[String]) -> TakeInfo {
        self.stop.store(true, Release);
        let (frames, files) = self.worker.take().and_then(|h| h.join().ok()).unwrap_or((0, Vec::new()));
        for f in &files {
            let _ = add_cues(f, self.rate, markers, names);
        }
        let _ = write_sidecars(&self.dir, markers, names);
        TakeInfo { dir: self.dir.clone(), frames, rate: self.rate, files, markers: markers.to_vec(), dropped: self.ring.dropped.load(Relaxed) }
    }
}

/// A file name from what the player typed: lower case letters, digits, `-` and `_`; `fallback` when nothing is left.
pub fn file_stem(name: &str, fallback: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c.to_ascii_lowercase() } else if c == ' ' { '-' } else { '\0' }).filter(|c| *c != '\0').collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() || s == "master" {
        fallback.to_string()
    } else {
        s
    }
}

/// `0:00:00` or `12:34`, for the screen.
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

pub fn marker_name(names: &[String], i: usize) -> String {
    names.get(i).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| format!("Chapter {}", i + 1))
}

fn hms(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// The chapter list text: `HH:MM:SS Title`, starting at 00:00:00 (what podcast hosts and YouTube take).
pub fn chapters_text(markers: &[f64], names: &[String]) -> String {
    let mut c = String::new();
    if markers.first().map(|s| *s > 0.5).unwrap_or(true) {
        c.push_str("00:00:00 Intro\n");
    }
    for (i, m) in markers.iter().enumerate() {
        c.push_str(&format!("{} {}\n", hms(*m), marker_name(names, i)));
    }
    c
}

/// An Audacity label track (`start<TAB>end<TAB>text`) and the chapter list.
pub fn write_sidecars(dir: &Path, markers: &[f64], names: &[String]) -> std::io::Result<()> {
    let mut a = String::new();
    for (i, m) in markers.iter().enumerate() {
        a.push_str(&format!("{:.6}\t{:.6}\t{}\n", m, m, marker_name(names, i)));
    }
    std::fs::write(dir.join("markers.txt"), a)?;
    std::fs::write(dir.join("chapters.txt"), chapters_text(markers, names))
}

fn u32le(x: u32) -> [u8; 4] {
    x.to_le_bytes()
}

/// Appends a `cue ` chunk and a `LIST adtl` of labels after the audio and fixes the RIFF size.
pub fn add_cues(path: &Path, rate: u32, markers: &[f64], names: &[String]) -> std::io::Result<()> {
    if markers.is_empty() {
        return Ok(());
    }
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
    let len = f.seek(SeekFrom::End(0))?;
    let mut tail = Vec::new();
    if len % 2 == 1 {
        tail.push(0u8);
    }
    let n = markers.len() as u32;
    tail.extend_from_slice(b"cue ");
    tail.extend_from_slice(&u32le(4 + 24 * n));
    tail.extend_from_slice(&u32le(n));
    for (i, m) in markers.iter().enumerate() {
        let pos = (m.max(0.0) * rate as f64).round() as u32;
        tail.extend_from_slice(&u32le(i as u32 + 1));
        tail.extend_from_slice(&u32le(pos));
        tail.extend_from_slice(b"data");
        tail.extend_from_slice(&u32le(0));
        tail.extend_from_slice(&u32le(0));
        tail.extend_from_slice(&u32le(pos));
    }
    let mut adtl = Vec::new();
    adtl.extend_from_slice(b"adtl");
    for i in 0..markers.len() {
        let mut text = marker_name(names, i).into_bytes();
        text.push(0);
        let sz = 4 + text.len() as u32;
        adtl.extend_from_slice(b"labl");
        adtl.extend_from_slice(&u32le(sz));
        adtl.extend_from_slice(&u32le(i as u32 + 1));
        adtl.extend_from_slice(&text);
        if sz % 2 == 1 {
            adtl.push(0);
        }
    }
    tail.extend_from_slice(b"LIST");
    tail.extend_from_slice(&u32le(adtl.len() as u32));
    tail.extend_from_slice(&adtl);
    f.seek(SeekFrom::End(0))?;
    f.write_all(&tail)?;
    let total = f.seek(SeekFrom::End(0))?;
    f.seek(SeekFrom::Start(4))?;
    f.write_all(&u32le((total - 8) as u32))?;
    Ok(())
}

/// Reads the cue points of a WAV back: (position in frames, label).
pub fn read_cues(path: &Path) -> Vec<(u32, String)> {
    let mut b = Vec::new();
    if File::open(path).and_then(|mut f| f.read_to_end(&mut b)).is_err() || b.len() < 12 {
        return Vec::new();
    }
    let rd = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let mut pos = 12usize;
    let mut cues: Vec<(u32, u32)> = Vec::new();
    let mut labels: Vec<(u32, String)> = Vec::new();
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let sz = rd(pos + 4) as usize;
        let body = pos + 8;
        if body + sz > b.len() {
            break;
        }
        if id == b"cue " && sz >= 4 {
            for k in 0..rd(body) as usize {
                let o = body + 4 + k * 24;
                if o + 24 > body + sz {
                    break;
                }
                cues.push((rd(o), rd(o + 4)));
            }
        } else if id == b"LIST" && sz >= 4 && &b[body..body + 4] == b"adtl" {
            let mut q = body + 4;
            while q + 8 <= body + sz {
                let ssz = rd(q + 4) as usize;
                if &b[q..q + 4] == b"labl" && ssz >= 4 && q + 8 + ssz <= b.len() {
                    let text: Vec<u8> = b[q + 12..q + 8 + ssz].iter().copied().take_while(|c| *c != 0).collect();
                    labels.push((rd(q + 8), String::from_utf8_lossy(&text).to_string()));
                }
                q += 8 + ssz + (ssz & 1);
            }
        }
        pos = body + sz + (sz & 1);
    }
    cues.iter().map(|(i, p)| (*p, labels.iter().find(|l| l.0 == *i).map(|l| l.1.clone()).unwrap_or_default())).collect()
}

/// Free space under `dir`, in bytes (0 when unknown).
pub fn free_bytes(dir: &Path) -> u64 {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let mut probe = dir.to_path_buf();
    while !probe.exists() {
        if !probe.pop() {
            return 0;
        }
    }
    let Ok(c) = CString::new(probe.as_os_str().as_bytes()) else { return 0 };
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut s) == 0 {
            (s.f_bavail as u64).saturating_mul(s.f_frsize as u64)
        } else {
            0
        }
    }
}

/// How many minutes the free space lasts with `files` stem files and the (stereo) master, 24-bit.
pub fn minutes_left(free: u64, rate: u32, files: usize) -> u64 {
    let per_sec = rate as u64 * 3 * (files as u64 + 2);
    free.checked_div(per_sec.max(1)).unwrap_or(0) / 60
}

/// The next free take folder under `root/show`: take-001, take-002, ...
pub fn next_take_dir(root: &Path, show: &str) -> PathBuf {
    let safe: String = show.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let base = root.join(if safe.is_empty() { "show".to_string() } else { safe });
    for n in 1..10_000 {
        let p = base.join(format!("take-{n:03}"));
        if !p.exists() {
            return p;
        }
    }
    base.join("take-9999")
}
