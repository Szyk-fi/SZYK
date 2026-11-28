//! MP3 export: after a take, the master (and the loudness-matched `master-final.wav`, and each stem) can be written as
//! MP3 beside the WAV (the WAV stays the original). Everything here runs on a worker thread, never on the audio
//! thread, and reports its progress through `Progress` (the SHOW panel draws the bar).
//!
//! * Encoder: `rusty_mp3` (pure Rust, Apache-2.0, no C, no dependencies): MPEG-1 Layer III, CBR 128 / 192 / 256 / 320
//!   kbps or VBR (about 190 kbps average, the LAME V2 class), joint stereo for the master, mono for the stems, and a
//!   LAME-style Info / Xing frame so players know the exact length and trim the encoder delay (gapless). LAME itself
//!   is LGPL and was not used (see docs/PODCAST.md, "MP3 and licences").
//! * Tags: an ID3v2.4 tag in front of the audio with the show (artist, album), the episode (title), the track number,
//!   the date, a comment, the genre "Podcast" and the encoder, and the chapter list as `CHAP` frames with a `CTOC`
//!   table of contents (id3.org "ID3v2 chapter frame addendum", read by Apple Podcasts, Overcast, Pocket Casts, VLC,
//!   ffmpeg and others). The chapters come from the take's markers; the same list goes into every file.
//! * A WAV rate MPEG does not have (96 kHz, say) is converted to 48 kHz first.

use super::clean::Resampler;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};

pub const RATE_NAMES: [&str; 5] = ["128", "192", "256", "320", "VBR"];
/// The VBR setting: LAME's V2 class, about 190 kbps on average.
pub const VBR_Q: f32 = 2.0;
const MPEG_RATES: [u32; 9] = [48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000];
pub const ENCODER_NAME: &str = "SZYK Rove Podcast (rusty_mp3)";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quality {
    Cbr(u32),
    Vbr,
}

impl Quality {
    pub fn from_index(i: usize) -> Quality {
        match i {
            0 => Quality::Cbr(128),
            1 => Quality::Cbr(192),
            2 => Quality::Cbr(256),
            3 => Quality::Cbr(320),
            _ => Quality::Vbr,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Quality::Cbr(k) => format!("{k} KBPS"),
            Quality::Vbr => "VBR ~190".to_string(),
        }
    }
}

/// What the encoder keeps in memory per minute of stereo audio, in MB, measured on a 60-minute 48 kHz stereo take
/// (`docs/PODCAST.md`, "MP3 quality"): the CBR 128 / 192 / 256 settings run `rusty_mp3`'s bit-reservoir mode, which
/// banks every frame of the file until the end; CBR 320 and VBR stream in a constant 2 MB.
pub fn bank_mb_per_min(q: Quality) -> f32 {
    match q {
        Quality::Cbr(k) if k <= 128 => 3.2,
        Quality::Cbr(k) if k <= 192 => 5.2,
        Quality::Cbr(k) if k <= 256 => 6.1,
        _ => 0.0,
    }
}

/// What an export may hold in memory (the device's RAM is not measured here: a decision for the product).
pub const MEMORY_BUDGET_MB: f32 = 512.0;

/// The longest file (minutes) the setting encodes within `MEMORY_BUDGET_MB`; `None` = no limit (320, VBR).
pub fn max_minutes(q: Quality, channels: usize) -> Option<f32> {
    max_minutes_in(q, channels, MEMORY_BUDGET_MB)
}

fn max_minutes_in(q: Quality, channels: usize, budget_mb: f32) -> Option<f32> {
    let per = bank_mb_per_min(q) * if channels <= 1 { 0.5 } else { 1.0 };
    if per <= 0.0 {
        None
    } else {
        Some(budget_mb / per)
    }
}

/// The setting a file of `minutes` is encoded at: `q`, or CBR 320 (which streams in constant memory) when `q` would bank
/// more than `budget_mb` of the file.
pub fn fit_quality(q: Quality, channels: usize, minutes: f32, budget_mb: f32) -> Quality {
    match max_minutes_in(q, channels, budget_mb) {
        Some(max) if minutes > max => Quality::Cbr(320),
        _ => q,
    }
}

/// The line that says an export fell back: "128 KBPS TOO LONG FOR RAM - USING 320". `None` when `asked` was kept.
pub fn fallback_note(asked: Quality, used: Quality) -> Option<String> {
    match (asked, used) {
        (Quality::Cbr(a), Quality::Cbr(u)) if a != u => Some(format!("{a} KBPS TOO LONG FOR RAM - USING {u}")),
        _ => None,
    }
}

/// What the tag says about the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub show: String,
    pub title: String,
    pub track: Option<u32>,
    pub date: String,
    pub comment: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub start_ms: u32,
    pub end_ms: u32,
    pub title: String,
}

/// The chapters for markers (seconds, label), as the chapter list text has them: an "Intro" from 0 when the first
/// marker is later than half a second. The last one ends at `total_secs`.
pub fn chapters_from(markers: &[(f64, String)], total_secs: f64) -> Vec<Chapter> {
    let mut starts: Vec<(f64, String)> = Vec::new();
    if markers.first().map(|m| m.0 > 0.5).unwrap_or(true) {
        starts.push((0.0, "Intro".to_string()));
    }
    for (i, (t, n)) in markers.iter().enumerate() {
        let name = if n.trim().is_empty() { format!("Chapter {}", i + 1) } else { n.clone() };
        starts.push((t.max(0.0), name));
    }
    let total_ms = (total_secs.max(0.0) * 1000.0).round() as u32;
    let mut out = Vec::new();
    for (i, (t, n)) in starts.iter().enumerate() {
        let s = ((t * 1000.0).round() as u32).min(total_ms);
        let e = starts.get(i + 1).map(|x| ((x.0 * 1000.0).round() as u32).min(total_ms)).unwrap_or(total_ms);
        out.push(Chapter { start_ms: s, end_ms: e.max(s), title: n.clone() });
    }
    out
}

/// Markers from a take's `markers.txt` (an Audacity label track: `start<TAB>end<TAB>text`).
pub fn read_markers(dir: &Path) -> Vec<(f64, String)> {
    let Ok(t) = std::fs::read_to_string(dir.join("markers.txt")) else { return Vec::new() };
    t.lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            let s: f64 = p.next()?.trim().parse().ok()?;
            let _e = p.next()?;
            Some((s, p.next().unwrap_or("").to_string()))
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------ ID3v2.4

fn syncsafe(n: u32) -> [u8; 4] {
    [((n >> 21) & 0x7F) as u8, ((n >> 14) & 0x7F) as u8, ((n >> 7) & 0x7F) as u8, (n & 0x7F) as u8]
}

fn unsyncsafe(b: &[u8]) -> u32 {
    ((b[0] as u32 & 0x7F) << 21) | ((b[1] as u32 & 0x7F) << 14) | ((b[2] as u32 & 0x7F) << 7) | (b[3] as u32 & 0x7F)
}

fn frame(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(10 + body.len());
    f.extend_from_slice(id);
    f.extend_from_slice(&syncsafe(body.len() as u32));
    f.extend_from_slice(&[0, 0]);
    f.extend_from_slice(body);
    f
}

fn text_body(s: &str) -> Vec<u8> {
    let mut b = vec![3u8]; // UTF-8
    b.extend_from_slice(s.as_bytes());
    b
}

fn text_frame(id: &[u8; 4], s: &str) -> Vec<u8> {
    frame(id, &text_body(s))
}

/// An element id for a chapter frame: ASCII, no null.
fn chap_id(i: usize) -> String {
    format!("chp{i}")
}

/// The whole tag (header, frames), ready to be written in front of the audio.
pub fn id3v2(tags: &Tags, chapters: &[Chapter]) -> Vec<u8> {
    let mut f: Vec<u8> = Vec::new();
    f.extend(text_frame(b"TIT2", &tags.title));
    if !tags.show.is_empty() {
        f.extend(text_frame(b"TPE1", &tags.show));
        f.extend(text_frame(b"TALB", &tags.show));
    }
    if let Some(t) = tags.track {
        f.extend(text_frame(b"TRCK", &t.to_string()));
    }
    if !tags.date.is_empty() {
        f.extend(text_frame(b"TDRC", &tags.date));
    }
    f.extend(text_frame(b"TCON", "Podcast"));
    f.extend(text_frame(b"TSSE", ENCODER_NAME));
    if !tags.comment.is_empty() {
        let mut b = vec![3u8];
        b.extend_from_slice(b"eng");
        b.push(0);
        b.extend_from_slice(tags.comment.as_bytes());
        f.extend(frame(b"COMM", &b));
    }
    if !chapters.is_empty() {
        // the table of contents: top level, ordered
        let mut toc = Vec::new();
        toc.extend_from_slice(b"toc\0");
        toc.push(0x03);
        toc.push(chapters.len().min(255) as u8);
        for i in 0..chapters.len().min(255) {
            toc.extend_from_slice(chap_id(i).as_bytes());
            toc.push(0);
        }
        toc.extend(text_frame(b"TIT2", "Chapters"));
        f.extend(frame(b"CTOC", &toc));
        for (i, c) in chapters.iter().enumerate().take(255) {
            let mut b = Vec::new();
            b.extend_from_slice(chap_id(i).as_bytes());
            b.push(0);
            b.extend_from_slice(&c.start_ms.to_be_bytes());
            b.extend_from_slice(&c.end_ms.to_be_bytes());
            b.extend_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
            b.extend_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
            b.extend(text_frame(b"TIT2", &c.title));
            f.extend(frame(b"CHAP", &b));
        }
    }
    let mut out = Vec::with_capacity(10 + f.len());
    out.extend_from_slice(b"ID3");
    out.extend_from_slice(&[4, 0, 0]);
    out.extend_from_slice(&syncsafe(f.len() as u32));
    out.extend(f);
    out
}

/// What `read_id3` finds (used by the tests and available to anything that wants to check a file).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Id3Info {
    pub version: u8,
    /// the tag's size including its 10-byte header: the audio starts here
    pub size: usize,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track: String,
    pub date: String,
    pub genre: String,
    pub encoder: String,
    pub comment: String,
    pub chapters: Vec<Chapter>,
    /// the element ids the table of contents lists, in order
    pub toc: Vec<String>,
    pub toc_top_level: bool,
}

fn text_of(body: &[u8]) -> String {
    if body.is_empty() {
        return String::new();
    }
    let s = &body[1..];
    match body[0] {
        3 | 0 => String::from_utf8_lossy(s).trim_end_matches('\0').to_string(),
        _ => {
            // UTF-16 with a byte order mark
            let (le, s) = if s.starts_with(&[0xFF, 0xFE]) { (true, &s[2..]) } else if s.starts_with(&[0xFE, 0xFF]) { (false, &s[2..]) } else { (true, s) };
            let u: Vec<u16> = s.chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
            String::from_utf16_lossy(&u).trim_end_matches('\0').to_string()
        }
    }
}

fn frames_of(mut b: &[u8], out: &mut Vec<([u8; 4], Vec<u8>)>) {
    while b.len() >= 10 && b[0] != 0 {
        let size = unsyncsafe(&b[4..8]) as usize;
        if 10 + size > b.len() {
            break;
        }
        out.push(([b[0], b[1], b[2], b[3]], b[10..10 + size].to_vec()));
        b = &b[10 + size..];
    }
}

pub fn read_id3(bytes: &[u8]) -> Option<Id3Info> {
    if bytes.len() < 10 || &bytes[..3] != b"ID3" {
        return None;
    }
    let size = unsyncsafe(&bytes[6..10]) as usize;
    if 10 + size > bytes.len() {
        return None;
    }
    let mut info = Id3Info { version: bytes[3], size: 10 + size, ..Id3Info::default() };
    let mut fr = Vec::new();
    frames_of(&bytes[10..10 + size], &mut fr);
    for (id, body) in fr {
        match &id {
            b"TIT2" => info.title = text_of(&body),
            b"TPE1" => info.artist = text_of(&body),
            b"TALB" => info.album = text_of(&body),
            b"TRCK" => info.track = text_of(&body),
            b"TDRC" => info.date = text_of(&body),
            b"TCON" => info.genre = text_of(&body),
            b"TSSE" => info.encoder = text_of(&body),
            b"COMM" if body.len() > 5 => info.comment = String::from_utf8_lossy(&body[5..]).trim_end_matches('\0').to_string(),
            b"CTOC" => {
                let z = body.iter().position(|c| *c == 0)?;
                let flags = *body.get(z + 1)?;
                let n = *body.get(z + 2)? as usize;
                info.toc_top_level = flags & 2 != 0;
                let mut p = z + 3;
                for _ in 0..n {
                    let e = p + body[p..].iter().position(|c| *c == 0)?;
                    info.toc.push(String::from_utf8_lossy(&body[p..e]).to_string());
                    p = e + 1;
                }
            }
            b"CHAP" => {
                let z = body.iter().position(|c| *c == 0)?;
                let p = z + 1;
                if body.len() < p + 16 {
                    return None;
                }
                let be = |o: usize| u32::from_be_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
                let mut sub = Vec::new();
                frames_of(&body[p + 16..], &mut sub);
                let title = sub.iter().find(|s| &s.0 == b"TIT2").map(|s| text_of(&s.1)).unwrap_or_default();
                info.chapters.push(Chapter { start_ms: be(p), end_ms: be(p + 4), title });
            }
            _ => {}
        }
    }
    Some(info)
}

// ------------------------------------------------------------------------------------------------ the encoder job

/// Shared between the worker and the screen.
#[derive(Default)]
pub struct Progress {
    /// frames (per channel) encoded, over all files of the job
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub files_done: AtomicU64,
    pub files_total: AtomicU64,
    pub cancel: AtomicBool,
    /// the bitrate that was asked for when a file was too long for it and went out at 320 instead (0 = nothing fell back)
    pub fell_back: AtomicU32,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        let t = self.total.load(Relaxed);
        if t == 0 {
            0.0
        } else {
            (self.done.load(Relaxed) as f32 / t as f32).clamp(0.0, 1.0)
        }
    }

    pub fn reset(&self) {
        for a in [&self.done, &self.total, &self.files_done, &self.files_total] {
            a.store(0, Relaxed);
        }
        self.cancel.store(false, Relaxed);
        self.fell_back.store(0, Relaxed);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Encoded {
    pub path: PathBuf,
    pub frames: u64,
    pub bytes: u64,
}

const CHUNK: usize = 4608;

fn err<E: std::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

struct Sink {
    out: std::io::BufWriter<std::fs::File>,
    bytes: u64,
    first_len: Option<usize>,
}

impl Sink {
    fn drain(&mut self, enc: &mut rusty_mp3::Mp3Encoder) -> Result<(), String> {
        while let Ok(p) = enc.next_packet() {
            if self.first_len.is_none() {
                self.first_len = Some(p.len());
            }
            self.out.write_all(&p).map_err(err)?;
            self.bytes += p.len() as u64;
        }
        Ok(())
    }
}

/// Hands the interleaved block in `pcm` (`ch` channels) to the encoder, converting the rate first when `rs` has
/// resamplers, and drains what the encoder has ready.
fn push_block(pcm: &mut Vec<f32>, ch: usize, out_rate: u32, enc: &mut rusty_mp3::Mp3Encoder, sink: &mut Sink, rs: &mut [Resampler]) -> Result<(), String> {
    if pcm.is_empty() {
        return Ok(());
    }
    if rs.is_empty() {
        enc.push_pcm_f32(pcm, ch as u16, out_rate).map_err(err)?;
    } else {
        let n = pcm.len() / ch;
        let mut outs: Vec<Vec<f32>> = vec![Vec::new(); ch];
        for (c, r) in rs.iter_mut().enumerate() {
            for i in 0..n {
                r.push(pcm[i * ch + c]);
                while r.ready() {
                    outs[c].push(r.next());
                }
            }
        }
        let m = outs.iter().map(|o| o.len()).min().unwrap_or(0);
        let mut il = Vec::with_capacity(m * ch);
        for i in 0..m {
            for o in outs.iter() {
                il.push(o[i]);
            }
        }
        enc.push_pcm_f32(&il, ch as u16, out_rate).map_err(err)?;
    }
    pcm.clear();
    sink.drain(enc)
}

/// One WAV to one MP3. `chapters` go into the tag as they are. Progress counts input frames.
pub fn encode_wav(src: &Path, dst: &Path, q: Quality, tags: &Tags, chapters: &[Chapter], prog: &Progress) -> Result<Encoded, String> {
    encode_wav_in(src, dst, q, tags, chapters, prog, MEMORY_BUDGET_MB)
}

/// `encode_wav` with the memory budget as an argument (the tests use a small one). A file too long for `q` within the
/// budget is encoded at CBR 320 and `prog.fell_back` carries the bitrate that was asked for.
pub fn encode_wav_in(src: &Path, dst: &Path, q: Quality, tags: &Tags, chapters: &[Chapter], prog: &Progress, budget_mb: f32) -> Result<Encoded, String> {
    let mut rd = hound::WavReader::open(src).map_err(err)?;
    let spec = rd.spec();
    let in_ch = spec.channels.max(1) as usize;
    let ch = in_ch.min(2);
    let scale = match spec.sample_format {
        hound::SampleFormat::Int => 1.0 / (1u64 << (spec.bits_per_sample.clamp(8, 32) - 1)) as f32,
        hound::SampleFormat::Float => 1.0,
    };
    let rate = spec.sample_rate;
    let minutes = rd.duration() as f32 / rate.max(1) as f32 / 60.0;
    let asked = q;
    let q = fit_quality(q, ch, minutes, budget_mb);
    if let (Quality::Cbr(a), Some(_)) = (asked, fallback_note(asked, q)) {
        prog.fell_back.store(a, Relaxed);
    }
    let (out_rate, mut rs): (u32, Vec<Resampler>) = if MPEG_RATES.contains(&rate) { (rate, Vec::new()) } else { (48_000, (0..ch).map(|_| Resampler::new(rate as f64 / 48_000.0)).collect()) };
    let mut enc = rusty_mp3::Mp3Encoder::new(match q {
        Quality::Cbr(k) => rusty_mp3::Mp3EncoderConfig { bitrate_kbps: k, vbr_quality: None },
        Quality::Vbr => rusty_mp3::Mp3EncoderConfig { bitrate_kbps: 0, vbr_quality: Some(rusty_mp3::vbr_quality_index(VBR_Q)) },
    });
    let tag = id3v2(tags, chapters);
    let mut sink = Sink { out: std::io::BufWriter::new(std::fs::File::create(dst).map_err(err)?), bytes: tag.len() as u64, first_len: None };
    sink.out.write_all(&tag).map_err(err)?;
    let mut pcm: Vec<f32> = Vec::with_capacity(CHUNK * ch);
    let mut frame_buf: Vec<f32> = Vec::with_capacity(in_ch);
    let mut in_frames = 0u64;
    let mut it: Box<dyn Iterator<Item = f32> + '_> = match spec.sample_format {
        hound::SampleFormat::Float => Box::new(rd.samples::<f32>().map_while(|s| s.ok())),
        hound::SampleFormat::Int => Box::new(rd.samples::<i32>().map_while(|s| s.ok()).map(move |s| s as f32 * scale)),
    };
    loop {
        frame_buf.clear();
        for _ in 0..in_ch {
            match it.next() {
                Some(s) => frame_buf.push(s),
                None => break,
            }
        }
        if frame_buf.len() < in_ch {
            break;
        }
        pcm.extend_from_slice(&frame_buf[..ch]);
        in_frames += 1;
        if pcm.len() >= CHUNK * ch {
            push_block(&mut pcm, ch, out_rate, &mut enc, &mut sink, &mut rs)?;
            prog.done.fetch_add(CHUNK as u64, Relaxed);
            if prog.cancel.load(Relaxed) {
                drop(sink);
                let _ = std::fs::remove_file(dst);
                return Err("CANCELLED".to_string());
            }
        }
    }
    let rest = (pcm.len() / ch) as u64;
    push_block(&mut pcm, ch, out_rate, &mut enc, &mut sink, &mut rs)?;
    prog.done.fetch_add(rest, Relaxed);
    enc.finish();
    sink.drain(&mut enc)?;
    sink.out.flush().map_err(err)?;
    // the Info / Xing frame, now with the final counts, over the placeholder that was written first
    if let (Some(t), Some(n)) = (enc.lame_tag_frame(), sink.first_len) {
        if t.len() == n {
            let mut f = sink.out.into_inner().map_err(|e| err(e.error()))?;
            f.seek(SeekFrom::Start(tag.len() as u64)).map_err(err)?;
            f.write_all(t).map_err(err)?;
            f.flush().map_err(err)?;
            return Ok(Encoded { path: dst.to_path_buf(), frames: in_frames, bytes: sink.bytes });
        }
    }
    Ok(Encoded { path: dst.to_path_buf(), frames: in_frames, bytes: sink.bytes })
}

/// Today's date, `YYYY-MM-DD` (UTC).
pub fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let days = (secs / 86_400) as i64;
    // days since 1970-01-01 to a civil date (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// The WAV files of a take that get an MP3: the master, the loudness-matched master when it exists, and (when `stems`)
/// every other WAV in the folder.
pub fn take_files(dir: &Path, stems: bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    for n in ["master.wav", "master-final.wav"] {
        if dir.join(n).is_file() {
            v.push(dir.join(n));
        }
    }
    if stems {
        let mut s: Vec<PathBuf> = std::fs::read_dir(dir).map(|r| r.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map(|e| e == "wav").unwrap_or(false)).collect()).unwrap_or_default();
        s.sort();
        for p in s {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if n != "master.wav" && n != "master-final.wav" {
                v.push(p);
            }
        }
    }
    v
}

/// The title a file gets: the episode for the masters, `episode - name` for a stem.
pub fn title_for(episode: &str, path: &Path) -> String {
    let stem = path.file_stem().and_then(|n| n.to_str()).unwrap_or("");
    if stem == "master" || stem == "master-final" {
        episode.to_string()
    } else {
        format!("{episode} - {}", stem.to_uppercase())
    }
}

/// The whole job on a take folder: every file of `take_files`, one after the other. Returns the MP3s written.
pub fn export_take(dir: &Path, q: Quality, stems: bool, show: &str, episode: &str, track: Option<u32>, prog: &Progress) -> Result<Vec<Encoded>, String> {
    let files = take_files(dir, stems);
    if files.is_empty() {
        return Err("NO WAV FILES IN THE TAKE".to_string());
    }
    prog.reset();
    let mut total = 0u64;
    let mut secs = 0.0f64;
    for f in &files {
        let r = hound::WavReader::open(f).map_err(err)?;
        total += r.duration() as u64;
        if f.file_name().map(|n| n == "master.wav").unwrap_or(false) {
            secs = r.duration() as f64 / r.spec().sample_rate.max(1) as f64;
        }
    }
    if secs == 0.0 {
        let r = hound::WavReader::open(&files[0]).map_err(err)?;
        secs = r.duration() as f64 / r.spec().sample_rate.max(1) as f64;
    }
    prog.total.store(total, Relaxed);
    prog.files_total.store(files.len() as u64, Relaxed);
    let chapters = chapters_from(&read_markers(dir), secs);
    let date = today();
    let mut out = Vec::new();
    for f in &files {
        let used = match hound::WavReader::open(f) {
            Ok(r) => fit_quality(q, (r.spec().channels as usize).clamp(1, 2), r.duration() as f32 / r.spec().sample_rate.max(1) as f32 / 60.0, MEMORY_BUDGET_MB),
            Err(_) => q,
        };
        let tags = Tags { show: show.to_string(), title: title_for(episode, f), track, date: date.clone(), comment: format!("Recorded and exported on a SZYK Rove. {}", used.label().to_lowercase()) };
        let dst = f.with_extension("mp3");
        out.push(encode_wav(f, &dst, q, &tags, &chapters, prog)?);
        prog.files_done.fetch_add(1, Relaxed);
    }
    Ok(out)
}
