//! The long take: the master (and/or the dry tapes) written to the card as 48 kHz, 24-bit stereo WAV, a new file
//! every gibibyte (so a FAT card's 4 GB limit is never near). The audio thread only pushes frames into a lock-free ring
//! (a stalled card drops frames and counts them; it never blocks); a writer thread drains the ring to disk.

use crate::util::AtomicF32;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex};

/// One gibibyte: the size at which a take goes on in a new file.
pub const SPLIT_BYTES: u64 = 1 << 30;
const RING_FRAMES: usize = 1 << 17;

/// A single-producer, single-consumer ring of stereo frames.
pub struct Ring2 {
    buf: Box<[AtomicU32]>,
    w: AtomicU64,
    r: AtomicU64,
    pub dropped: AtomicU32,
}

impl Ring2 {
    pub fn new() -> Ring2 {
        Ring2 { buf: (0..RING_FRAMES * 2).map(|_| AtomicU32::new(0)).collect(), w: AtomicU64::new(0), r: AtomicU64::new(0), dropped: AtomicU32::new(0) }
    }
    /// Audio thread: one frame in (dropped when the ring is full).
    #[inline]
    pub fn push(&self, l: f32, r: f32) {
        let w = self.w.load(Relaxed);
        if w - self.r.load(Acquire) >= RING_FRAMES as u64 {
            self.dropped.fetch_add(1, Relaxed);
            return;
        }
        let i = (w as usize & (RING_FRAMES - 1)) * 2;
        self.buf[i].store(l.to_bits(), Relaxed);
        self.buf[i + 1].store(r.to_bits(), Relaxed);
        self.w.store(w + 1, Release);
    }
    /// Writer thread: up to `max` frames out.
    pub fn pop(&self, out: &mut Vec<[f32; 2]>, max: usize) -> usize {
        let r = self.r.load(Relaxed);
        let avail = (self.w.load(Acquire) - r).min(max as u64);
        for k in 0..avail {
            let i = ((r + k) as usize & (RING_FRAMES - 1)) * 2;
            out.push([f32::from_bits(self.buf[i].load(Relaxed)), f32::from_bits(self.buf[i + 1].load(Relaxed))]);
        }
        self.r.store(r + avail, Release);
        avail as usize
    }
    pub fn reset(&self) {
        self.r.store(self.w.load(Acquire), Release);
        self.dropped.store(0, Relaxed);
    }
}

/// What the screen, the audio thread and the writer share about a take.
pub struct RecShared {
    pub master: Ring2,
    pub dry: Ring2,
    /// The audio thread pushes while this is up. Bit 0: master, bit 1: dry tapes.
    pub kinds: AtomicU32,
    pub stop: AtomicBool,
    pub running: AtomicBool,
    pub rate: AtomicU32,
    pub split: AtomicU64,
    pub frames: AtomicU64,
    pub files: Mutex<Vec<PathBuf>>,
    pub dir: Mutex<Option<PathBuf>>,
    pub error: Mutex<String>,
    pub gain_peak: AtomicF32,
    handle: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl RecShared {
    pub fn new() -> RecShared {
        RecShared {
            master: Ring2::new(),
            dry: Ring2::new(),
            kinds: AtomicU32::new(0),
            stop: AtomicBool::new(false),
            running: AtomicBool::new(false),
            rate: AtomicU32::new(48_000),
            split: AtomicU64::new(SPLIT_BYTES),
            frames: AtomicU64::new(0),
            files: Mutex::new(Vec::new()),
            dir: Mutex::new(None),
            error: Mutex::new(String::new()),
            gain_peak: AtomicF32::new(0.0),
            handle: Mutex::new(None),
        }
    }
    pub fn active(&self) -> bool {
        self.kinds.load(Relaxed) != 0
    }
    pub fn folder(&self) -> PathBuf {
        self.dir.lock().ok().and_then(|d| d.clone()).unwrap_or_else(|| crate::apps::sd_browser::sd_root().join("recordings"))
    }
}

struct Take {
    w: Option<hound::WavWriter<std::io::BufWriter<std::fs::File>>>,
    bytes: u64,
    index: u32,
    kind: &'static str,
    stamp: u64,
}

impl Take {
    fn new(kind: &'static str, stamp: u64) -> Take {
        Take { w: None, bytes: 0, index: 0, kind, stamp }
    }
    fn open(&mut self, rs: &RecShared) -> Result<(), String> {
        let dir = rs.folder();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        self.index += 1;
        let path = dir.join(format!("fathom-{}-{}-{:04}.wav", self.stamp, self.kind, self.index));
        let spec = hound::WavSpec { channels: 2, sample_rate: rs.rate.load(Relaxed).max(8000), bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
        let w = hound::WavWriter::create(&path, spec).map_err(|e| format!("{}: {e}", path.display()))?;
        self.w = Some(w);
        self.bytes = 0;
        if let Ok(mut f) = rs.files.lock() {
            f.push(path);
        }
        Ok(())
    }
    fn write(&mut self, rs: &RecShared, frames: &[[f32; 2]]) -> Result<(), String> {
        for f in frames {
            if self.w.is_none() {
                self.open(rs)?;
            }
            let Some(w) = self.w.as_mut() else { return Ok(()) };
            for c in 0..2 {
                let v = (f[c].clamp(-1.0, 1.0) * 8_388_607.0).round() as i32;
                w.write_sample(v).map_err(|e| e.to_string())?;
            }
            self.bytes += 6;
            if self.bytes >= rs.split.load(Relaxed) {
                self.close()?;
            }
        }
        Ok(())
    }
    fn close(&mut self) -> Result<(), String> {
        if let Some(w) = self.w.take() {
            w.finalize().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// Starts a take (`kinds` bit 0 master, bit 1 dry tapes) and its writer thread. The audio thread begins pushing at once.
pub fn start(rs: &Arc<RecShared>, kinds: u32, rate: u32, stamp: u64) -> Result<(), String> {
    if rs.running.load(Acquire) {
        return Err("A take is already being written".into());
    }
    if kinds == 0 {
        return Err("Long take is off".into());
    }
    let dir = rs.folder();
    std::fs::create_dir_all(&dir).map_err(|e| format!("The card folder cannot be made: {e}"))?;
    rs.master.reset();
    rs.dry.reset();
    rs.rate.store(rate, Relaxed);
    rs.frames.store(0, Relaxed);
    rs.stop.store(false, Relaxed);
    if let Ok(mut f) = rs.files.lock() {
        f.clear();
    }
    if let Ok(mut e) = rs.error.lock() {
        e.clear();
    }
    rs.running.store(true, Release);
    let rs2 = Arc::clone(rs);
    let h = std::thread::Builder::new()
        .name("fathom-take".into())
        .spawn(move || {
            let mut master = Take::new("master", stamp);
            let mut dry = Take::new("dry", stamp);
            let mut buf: Vec<[f32; 2]> = Vec::with_capacity(8192);
            let mut fail = |e: String, rs: &RecShared| {
                if let Ok(mut s) = rs.error.lock() {
                    *s = e;
                }
            };
            loop {
                let stopping = rs2.stop.load(Acquire);
                let mut got = 0;
                buf.clear();
                let n = rs2.master.pop(&mut buf, 8192);
                if n > 0 {
                    got += n;
                    if let Err(e) = master.write(&rs2, &buf) {
                        fail(e, &rs2);
                    }
                    rs2.frames.fetch_add(n as u64, Relaxed);
                }
                buf.clear();
                let n = rs2.dry.pop(&mut buf, 8192);
                if n > 0 {
                    got += n;
                    if let Err(e) = dry.write(&rs2, &buf) {
                        fail(e, &rs2);
                    }
                }
                if got == 0 {
                    if stopping {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(4));
                }
            }
            if let Err(e) = master.close() {
                fail(e, &rs2);
            }
            if let Err(e) = dry.close() {
                fail(e, &rs2);
            }
            rs2.running.store(false, Release);
        })
        .map_err(|e| e.to_string())?;
    if let Ok(mut g) = rs.handle.lock() {
        *g = Some(h);
    }
    rs.kinds.store(kinds, Release);
    Ok(())
}

/// Ends the take: the audio thread stops pushing, the writer drains what is left, closes the files and exits.
pub fn stop(rs: &RecShared) {
    rs.kinds.store(0, Release);
    rs.stop.store(true, Release);
    let h = rs.handle.lock().ok().and_then(|mut g| g.take());
    if let Some(h) = h {
        let _ = h.join();
    }
    rs.running.store(false, Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fathom-rec-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_ring_hands_frames_over_in_order_and_drops_when_full() {
        let r = Ring2::new();
        for i in 0..1000 {
            r.push(i as f32, -(i as f32));
        }
        let mut out = Vec::new();
        assert_eq!(r.pop(&mut out, 600), 600);
        assert_eq!(r.pop(&mut out, 600), 400);
        assert_eq!(out[0], [0.0, 0.0]);
        assert_eq!(out[999], [999.0, -999.0]);
        for _ in 0..(RING_FRAMES + 10) {
            r.push(1.0, 1.0);
        }
        assert_eq!(r.dropped.load(Relaxed), 10);
    }

    #[test]
    fn a_take_is_a_24_bit_stereo_wav_of_the_right_length_and_splits_at_the_limit() {
        let rs = Arc::new(RecShared::new());
        let dir = temp("split");
        *rs.dir.lock().unwrap() = Some(dir.clone());
        // a tiny split size stands in for the gibibyte (the same code path)
        rs.split.store(6 * 20_000, Relaxed);
        start(&rs, 1, 48_000, 1234).unwrap();
        for i in 0..50_000 {
            let v = (i as f32 * 0.01).sin() * 0.5;
            rs.master.push(v, -v);
            if i % 4000 == 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        stop(&rs);
        let files = rs.files.lock().unwrap().clone();
        assert_eq!(files.len(), 3, "20000 + 20000 + 10000 frames: {files:?}");
        let mut total = 0;
        for (k, f) in files.iter().enumerate() {
            let r = hound::WavReader::open(f).unwrap();
            let s = r.spec();
            assert_eq!((s.channels, s.sample_rate, s.bits_per_sample, s.sample_format), (2, 48_000, 24, hound::SampleFormat::Int));
            assert!(f.file_name().unwrap().to_string_lossy().ends_with(&format!("master-{:04}.wav", k + 1)));
            total += r.duration();
        }
        assert_eq!(total, 50_000, "not one frame lost");
        // the samples are what was pushed
        let mut r = hound::WavReader::open(&files[0]).unwrap();
        let first: Vec<i32> = r.samples::<i32>().take(4).map(|s| s.unwrap()).collect();
        assert_eq!(first[0], 0);
        assert_eq!(first[1], 0);
        let expect = ((0.01f32.sin() * 0.5) * 8_388_607.0).round() as i32;
        assert_eq!(first[2], expect);
        assert_eq!(first[3], -expect);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn both_makes_two_files_and_a_second_start_is_refused() {
        let rs = Arc::new(RecShared::new());
        let dir = temp("both");
        *rs.dir.lock().unwrap() = Some(dir.clone());
        start(&rs, 3, 44_100, 77).unwrap();
        assert!(start(&rs, 3, 44_100, 78).is_err());
        for i in 0..1000 {
            rs.master.push(0.1, 0.1);
            rs.dry.push(0.2 + i as f32 * 1e-5, 0.2);
        }
        stop(&rs);
        let files = rs.files.lock().unwrap().clone();
        assert_eq!(files.len(), 2);
        assert!(files.iter().any(|f| f.to_string_lossy().contains("-master-")) && files.iter().any(|f| f.to_string_lossy().contains("-dry-")));
        assert_eq!(hound::WavReader::open(&files[0]).unwrap().spec().sample_rate, 44_100);
        assert!(start(&rs, 0, 48_000, 1).is_err(), "off is refused");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
