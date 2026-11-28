//! The recorder: the audio thread pushes frames of (master L, master R, seven channel stems) into a lock-free ring, a
//! writer thread turns them into WAV files (one master and one file per live channel; 16-bit, 24-bit or 32-bit float, at
//! 44.1, 48 or 96 kHz, as RECORD QUALITY says; streamed to the card as they come, nothing but the ring and a 64 KiB buffer
//! a file is held in memory), and when the take ends the markers go into the files as a `cue ` + `LIST adtl` chunk pair (what editors
//! such as Audacity, Reaper and Hindenburg read) and into two text sidecars.

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::Arc;

use super::clean::Resampler;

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

    /// Frames waiting for the writer.
    pub fn len(&self) -> usize {
        self.head.load(Acquire).wrapping_sub(self.tail.load(Acquire))
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Frames the ring holds at most (the writer's only buffer besides the file's own 64 KiB).
    pub const CAPACITY: usize = RING_FRAMES;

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
    /// the writer stopped because the card was full
    pub full: bool,
    pub format: RecFormat,
}


/// How deep the samples in the files are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    B16,
    B24,
    F32,
}

pub const DEPTH_NAMES: [&str; 3] = ["16-BIT", "24-BIT", "32-BIT FLOAT"];
pub const FILE_RATES: [u32; 3] = [44_100, 48_000, 96_000];
pub const RATE_NAMES: [&str; 3] = ["44.1 KHZ", "48 KHZ", "96 KHZ"];
pub const PRESET_NAMES: [&str; 4] = ["VOICE SMALL", "STANDARD", "HIGH", "CUSTOM"];

impl Depth {
    pub fn from_index(i: usize) -> Depth {
        match i {
            0 => Depth::B16,
            2 => Depth::F32,
            _ => Depth::B24,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Depth::B16 => 0,
            Depth::B24 => 1,
            Depth::F32 => 2,
        }
    }

    pub fn bytes(self) -> u32 {
        match self {
            Depth::B16 => 2,
            Depth::B24 => 3,
            Depth::F32 => 4,
        }
    }
}

/// What the take is written as: the RECORD QUALITY setting. The desk runs at the host's rate; the files are at `rate`
/// (the recorder resamples when they differ, `Resampler`, in the take's own time so that the alignment is kept).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecFormat {
    pub depth: Depth,
    pub rate: u32,
    /// one file per live channel besides the master
    pub stems: bool,
    /// a stem is two identical channels (for hosts and editors that want stereo tracks)
    pub stems_stereo: bool,
    /// the master is one channel, the mean of left and right
    pub master_mono: bool,
}

impl RecFormat {
    pub const VOICE_SMALL: RecFormat = RecFormat { depth: Depth::B16, rate: 44_100, stems: false, stems_stereo: false, master_mono: true };
    pub const STANDARD: RecFormat = RecFormat { depth: Depth::B24, rate: 48_000, stems: true, stems_stereo: false, master_mono: false };
    pub const HIGH: RecFormat = RecFormat { depth: Depth::F32, rate: 96_000, stems: true, stems_stereo: false, master_mono: false };

    pub fn preset(k: usize) -> RecFormat {
        match k {
            0 => RecFormat::VOICE_SMALL,
            2 => RecFormat::HIGH,
            _ => RecFormat::STANDARD,
        }
    }

    /// Which preset this is, or 3 (CUSTOM) when it is none of them.
    pub fn preset_of(&self) -> usize {
        (0..3).find(|k| RecFormat::preset(*k) == *self).unwrap_or(3)
    }

    /// The setting that 24-bit files at the engine's own rate are (what `Recorder::start` writes).
    pub fn at_rate(rate: u32) -> RecFormat {
        RecFormat { rate, ..RecFormat::STANDARD }
    }

    pub fn master_channels(&self) -> u32 {
        if self.master_mono { 1 } else { 2 }
    }

    pub fn stem_channels(&self) -> u32 {
        if self.stems_stereo { 2 } else { 1 }
    }

    /// Files a take of `stems` live channels makes.
    pub fn files(&self, stems: usize) -> usize {
        1 + if self.stems { stems } else { 0 }
    }

    /// Bytes written a second for `stems` live channels (the audio, not the headers).
    pub fn bytes_per_sec(&self, stems: usize) -> u64 {
        let ch = self.master_channels() as u64 + if self.stems { stems as u64 * self.stem_channels() as u64 } else { 0 };
        self.rate as u64 * self.depth.bytes() as u64 * ch
    }

    pub fn mb_per_min(&self, stems: usize) -> f32 {
        self.bytes_per_sec(stems) as f32 * 60.0 / 1.0e6
    }

    /// A short description for the panels: "24-BIT 48 KHZ".
    pub fn label(&self) -> String {
        let r = FILE_RATES.iter().position(|x| *x == self.rate).map(|i| RATE_NAMES[i].to_string()).unwrap_or_else(|| format!("{:.1} KHZ", self.rate as f32 / 1000.0));
        format!("{} {}", DEPTH_NAMES[self.depth.index()], r)
    }

    /// The word the take card carries: "24B 48K".
    pub fn short(&self) -> String {
        let d = match self.depth {
            Depth::B16 => "16B",
            Depth::B24 => "24B",
            Depth::F32 => "32F",
        };
        format!("{d} {}K", if self.rate % 1000 == 0 { format!("{}", self.rate / 1000) } else { format!("{:.1}", self.rate as f32 / 1000.0) })
    }
}

/// How long (minutes) `free` bytes last with this format and `stems` live channels.
pub fn minutes_left_fmt(free: u64, fmt: &RecFormat, stems: usize) -> u64 {
    free.checked_div(fmt.bytes_per_sec(stems).max(1)).unwrap_or(0) / 60
}

/// A file that fails like a full card: it takes `left` more bytes (shared by every file of the take), writes the part
/// that fits, and then reports `StorageFull`. Rewriting a header (after a seek) is never refused, like on a real disk.
struct Card {
    f: File,
    left: Option<Arc<AtomicU64>>,
    rewound: bool,
}

impl Write for Card {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut n = buf.len();
        if let (Some(l), false) = (&self.left, self.rewound) {
            let have = l.load(Relaxed) as usize;
            if have == 0 && !buf.is_empty() {
                return Err(std::io::Error::new(std::io::ErrorKind::StorageFull, "no space left on device"));
            }
            n = n.min(have);
            l.fetch_sub(n as u64, Relaxed);
        }
        self.f.write(&buf[..n])
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.f.flush()
    }
}

impl Seek for Card {
    fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
        if let SeekFrom::Start(_) = p {
            self.rewound = true;
        }
        self.f.seek(p)
    }
}

type Wav = hound::WavWriter<BufWriter<Card>>;

/// What the recorder can be told that the app never sets: the free-space reading (the tests feed a falling number) and
/// a quota in bytes (the tests' full card).
#[derive(Clone, Default)]
pub struct Opts {
    pub space: Option<Arc<dyn Fn() -> u64 + Send + Sync>>,
    pub quota: Option<Arc<AtomicU64>>,
}

fn writer_for(path: &Path, channels: u16, rate: u32, depth: Depth, quota: &Option<Arc<AtomicU64>>) -> Option<Wav> {
    let (bits, sf) = match depth {
        Depth::B16 => (16, hound::SampleFormat::Int),
        Depth::B24 => (24, hound::SampleFormat::Int),
        Depth::F32 => (32, hound::SampleFormat::Float),
    };
    let spec = hound::WavSpec { channels, sample_rate: rate, bits_per_sample: bits, sample_format: sf };
    let f = File::create(path).ok()?;
    hound::WavWriter::new(BufWriter::with_capacity(64 * 1024, Card { f, left: quota.clone(), rewound: false }), spec).ok()
}

#[inline]
fn to_i24(x: f32) -> i32 {
    (x.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32
}

/// One file being written: the resampling from the desk's rate to the file's, the word size, the dither, the channels.
struct Stream {
    wav: Option<Wav>,
    depth: Depth,
    /// channels in the file, and channels that carry signal (a stereo stem is one signal twice)
    chans: usize,
    sig: usize,
    rs: Vec<Resampler>,
    step: f64,
    n_in: u64,
    n_out: u64,
    rng: u32,
    fail: Arc<AtomicBool>,
}

impl Stream {
    fn new(wav: Option<Wav>, depth: Depth, chans: usize, sig: usize, step: f64, seed: u32, fail: Arc<AtomicBool>) -> Stream {
        let rs = if (step - 1.0).abs() < 1e-12 { Vec::new() } else { (0..sig).map(|_| Resampler::with_half(step, 32)).collect() };
        Stream { wav, depth, chans, sig, rs, step, n_in: 0, n_out: 0, rng: seed | 1, fail }
    }

    /// Uniform in [0, 1).
    #[inline]
    fn uni(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / 16_777_216.0
    }

    #[inline]
    fn put(&mut self, v: f32) {
        let r = match self.depth {
            Depth::B16 => {
                // TPDF dither of one LSB each side (the sum of two uniform variables), so that the rounding error is noise
                // that does not depend on the signal
                let d = self.uni() - self.uni();
                let s = (v * 32_767.0 + d).round().clamp(-32_768.0, 32_767.0) as i16;
                self.wav.as_mut().map(|w| w.write_sample(s))
            }
            Depth::B24 => self.wav.as_mut().map(|w| w.write_sample(to_i24(v))),
            Depth::F32 => self.wav.as_mut().map(|w| w.write_sample(v)),
        };
        if let Some(Err(_)) = r {
            self.fail.store(true, Release);
        }
    }

    fn emit(&mut self, y: [f32; 2]) {
        for k in 0..self.chans {
            self.put(y[k.min(self.sig - 1)]);
        }
        self.n_out += 1;
    }

    /// One frame of the desk's rate (a mono stream uses `x[0]`).
    fn push(&mut self, x: [f32; 2]) {
        self.n_in += 1;
        if self.rs.is_empty() {
            self.emit(x);
            return;
        }
        for c in 0..self.sig {
            self.rs[c].push(x[c]);
        }
        while self.rs[0].ready() {
            let mut y = [0.0f32; 2];
            for c in 0..self.sig {
                y[c] = self.rs[c].next();
            }
            self.emit(y);
        }
    }

    /// The end of the take: the samples the converter was still waiting for, then the header.
    fn finish(mut self) -> u64 {
        if !self.rs.is_empty() && !self.fail.load(Acquire) {
            let want = ((self.n_in as f64 / self.step) - 1e-6).ceil().max(0.0) as u64;
            for _ in 0..40 {
                for c in 0..self.sig {
                    self.rs[c].push(0.0);
                }
            }
            while self.n_out < want && self.rs[0].ready() {
                let mut y = [0.0f32; 2];
                for c in 0..self.sig {
                    y[c] = self.rs[c].next();
                }
                self.emit(y);
            }
        }
        if let Some(w) = self.wav.take() {
            let _ = w.finalize();
        }
        self.n_out
    }
}

/// What the writer thread does with the frames the ring hands it: it drops the first `skip_master` frames of the master
/// and the first `skip_stem` frames of the stems (the time the signal needs to come through the strips, so that file
/// sample 0 is the input at the instant REC was pressed, see `engine::path_latency`), and holds the stems back by the
/// difference so that every file in the take ends at the same sample.
struct Sink {
    master: Stream,
    mono: bool,
    stems: Vec<(usize, Stream)>,
    seen: u64,
    skip_master: u64,
    skip_stem: u64,
    hold: std::collections::VecDeque<[f32; TRACKS]>,
    lag: usize,
    fail: Arc<AtomicBool>,
    /// nothing more is written (the card is full, or nearly)
    closed: bool,
}

impl Sink {
    fn push(&mut self, f: &[f32; TRACKS]) {
        if self.closed {
            return;
        }
        let i = self.seen;
        self.seen += 1;
        if i >= self.skip_master {
            self.master.push(if self.mono { [(f[0] + f[1]) * 0.5, 0.0] } else { [f[0], f[1]] });
        }
        if i >= self.skip_stem {
            self.hold.push_back(*f);
            if self.hold.len() > self.lag {
                if let Some(g) = self.hold.pop_front() {
                    for (k, w) in self.stems.iter_mut() {
                        w.push([g[*k], 0.0]);
                    }
                }
            }
        }
        if self.fail.load(Acquire) {
            self.closed = true;
        }
    }
}

pub struct Recorder {
    pub ring: Arc<Ring>,
    stop: Arc<AtomicBool>,
    full: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<(u64, Vec<PathBuf>)>>,
    dir: PathBuf,
    fmt: RecFormat,
}

/// What a take keeps free on the card when it stops by itself: room for the cue chunks and the sidecars, and two seconds.
const RESERVE_BYTES: u64 = 4_000_000;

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
        Recorder::start_fmt(dir, rate, &RecFormat::at_rate(rate), live, names, skip_stem, skip_master, Opts::default())
    }

    /// The whole thing: the desk runs at `engine_rate`, the files are written as `fmt` says (resampled when the rates
    /// differ), the take stops by itself when the card has less than a few seconds left (`full()`).
    #[allow(clippy::too_many_arguments)]
    pub fn start_fmt(dir: &Path, engine_rate: u32, fmt: &RecFormat, live: [bool; 7], names: &[String], skip_stem: usize, skip_master: usize, opts: Opts) -> Option<Recorder> {
        std::fs::create_dir_all(dir).ok()?;
        let ring = Arc::new(Ring::new());
        let stop = Arc::new(AtomicBool::new(false));
        let full = Arc::new(AtomicBool::new(false));
        let fail = Arc::new(AtomicBool::new(false));
        let step = engine_rate.max(1) as f64 / fmt.rate.max(1) as f64;
        let mc = fmt.master_channels() as usize;
        let mw = writer_for(&dir.join("master.wav"), mc as u16, fmt.rate, fmt.depth, &opts.quota)?;
        let master = Stream::new(Some(mw), fmt.depth, mc, if fmt.master_mono { 1 } else { 2 }, step, 0x1234_5679, Arc::clone(&fail));
        let mut stems: Vec<(usize, Stream)> = Vec::new();
        let mut files = vec![dir.join("master.wav")];
        let mut used: Vec<String> = vec!["master".to_string()];
        let sc = fmt.stem_channels() as usize;
        if fmt.stems {
            for (c, on) in live.iter().enumerate() {
                if *on {
                    let mut stem = file_stem(names.get(c).map(|s| s.as_str()).unwrap_or(""), TRACK_NAMES[1 + c]);
                    if used.contains(&stem) {
                        stem = format!("{}-{}", stem, c + 1);
                    }
                    used.push(stem.clone());
                    let p = dir.join(format!("{stem}.wav"));
                    if let Some(w) = writer_for(&p, sc as u16, fmt.rate, fmt.depth, &opts.quota) {
                        stems.push((2 + c, Stream::new(Some(w), fmt.depth, sc, 1, step, 0x9E37_79B1u32.wrapping_mul(c as u32 + 3), Arc::clone(&fail))));
                        files.push(p);
                    }
                }
            }
        }
        let skip_master = skip_master.max(skip_stem);
        let mut sink = Sink { master, mono: fmt.master_mono, stems, seen: 0, skip_master: skip_master as u64, skip_stem: skip_stem as u64, hold: std::collections::VecDeque::with_capacity(skip_master - skip_stem + 2), lag: skip_master - skip_stem, fail, closed: false };
        let (r2, s2, full2) = (Arc::clone(&ring), Arc::clone(&stop), Arc::clone(&full));
        let space = opts.space.clone().unwrap_or_else(|| {
            let d = dir.to_path_buf();
            Arc::new(move || free_bytes(&d))
        });
        let reserve = RESERVE_BYTES + 2 * fmt.bytes_per_sec(sink.stems.len());
        let fmt2 = *fmt;
        let worker = std::thread::Builder::new()
            .name("podcast-writer".into())
            .spawn(move || {
                let mut f = [0.0f32; TRACKS];
                let mut last_look = std::time::Instant::now() - std::time::Duration::from_secs(1);
                loop {
                    let mut n = 0;
                    while n < 20_000 && r2.pop(&mut f) {
                        sink.push(&f);
                        n += 1;
                    }
                    // the card: a look at what is free four times a second; short of the reserve, the files are closed
                    if !sink.closed && last_look.elapsed() >= std::time::Duration::from_millis(250) {
                        last_look = std::time::Instant::now();
                        if space() < reserve {
                            sink.closed = true;
                        }
                    }
                    if sink.closed {
                        full2.store(true, Release);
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
                let frames = sink.master.finish();
                for (_, w) in sink.stems {
                    w.finish();
                }
                for p in &files {
                    let _ = repair_header(p, if p.file_name().map(|n| n == "master.wav").unwrap_or(false) { fmt2.master_channels() * fmt2.depth.bytes() } else { fmt2.stem_channels() * fmt2.depth.bytes() });
                }
                (frames, files)
            })
            .ok()?;
        Some(Recorder { ring, stop, full, worker: Some(worker), dir: dir.to_path_buf(), fmt: *fmt })
    }

    /// True once the writer has closed the files because the card is full (or nearly): the app ends the take.
    pub fn full(&self) -> bool {
        self.full.load(Acquire)
    }

    pub fn format(&self) -> RecFormat {
        self.fmt
    }

    /// Ends the take: waits for the writer, then writes the markers (seconds from the start of the take).
    pub fn finish(mut self, markers: &[f64], names: &[String]) -> TakeInfo {
        self.stop.store(true, Release);
        let (frames, files) = self.worker.take().and_then(|h| h.join().ok()).unwrap_or((0, Vec::new()));
        for f in &files {
            let _ = add_cues_safe(f, self.fmt.rate, markers, names);
        }
        let _ = write_sidecars(&self.dir, markers, names);
        TakeInfo { dir: self.dir.clone(), frames, rate: self.fmt.rate, files, markers: markers.to_vec(), dropped: self.ring.dropped.load(Relaxed), full: self.full.load(Acquire), format: self.fmt }
    }
}

/// Makes a WAV the writer was cut off in readable: the data chunk is the whole number of frames that is on the disk and
/// both sizes in the header say so. (A file that was finished normally is not changed.) Only for a file with nothing
/// after the data (the cue chunks are added after this).
pub fn repair_header(path: &Path, block: u32) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
    let len = f.seek(SeekFrom::End(0))?;
    let mut h = vec![0u8; len.min(256) as usize];
    f.seek(SeekFrom::Start(0))?;
    f.read_exact(&mut h)?;
    if h.len() < 12 || &h[0..4] != b"RIFF" || &h[8..12] != b"WAVE" {
        return Ok(());
    }
    // the chunks before the audio: `fmt ` (16, 18 or 40 bytes), maybe `fact`
    let mut at = 12usize;
    let dpos = loop {
        if at + 8 > h.len() {
            return Ok(());
        }
        let sz = u32::from_le_bytes([h[at + 4], h[at + 5], h[at + 6], h[at + 7]]) as usize;
        if &h[at..at + 4] == b"data" {
            break at;
        }
        at += 8 + sz + (sz & 1);
    };
    let start = dpos as u64 + 8;
    if len < start {
        return Ok(());
    }
    let block = block.max(1) as u64;
    let data = (len - start) / block * block;
    let declared = u32::from_le_bytes([h[dpos + 4], h[dpos + 5], h[dpos + 6], h[dpos + 7]]) as u64;
    let riff = u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as u64;
    if declared == data && riff == start - 8 + data && len == start + data {
        return Ok(());
    }
    f.set_len(start + data)?;
    f.seek(SeekFrom::Start(4))?;
    f.write_all(&((start - 8 + data) as u32).to_le_bytes())?;
    f.seek(SeekFrom::Start(dpos as u64 + 4))?;
    f.write_all(&(data as u32).to_le_bytes())?;
    Ok(())
}

/// `add_cues`, and when it cannot finish (no room) the file goes back to what it was.
fn add_cues_safe(path: &Path, rate: u32, markers: &[f64], names: &[String]) -> std::io::Result<()> {
    let before = std::fs::metadata(path)?.len();
    let r = add_cues(path, rate, markers, names);
    if r.is_err() {
        let f = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
        f.set_len(before)?;
        let mut f = f;
        f.seek(SeekFrom::Start(4))?;
        f.write_all(&((before - 8) as u32).to_le_bytes())?;
    }
    r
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
