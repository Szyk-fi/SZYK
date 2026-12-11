//! The DJ library: a cached index of the media folder with tags, BPM, key and
//! energy, plus search, sort, filters and harmonic/tempo "what mixes with this"
//! ranking. Nothing here runs on the audio thread. Scanning, tag reading and
//! analysis are meant for a worker thread; the app only calls `view`.
//!
//! Why an index and not "read the folder each time": BPM and key need a full
//! decode, which is seconds per track, so it is done once in the background
//! and cached next to the other DJ files in `saves/dj/library.json`. A cached
//! entry is trusted only while the file's size and modified time still match.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub duration: f32,
    /// 0 until analysed (or tagged).
    pub bpm: f32,
    /// Pitch class 0..11 (C = 0) and minor flag, from the harmonic analysis.
    pub key: Option<(u8, bool)>,
    /// 0..1 loudness-weighted brightness, used for "build" vs "peak" ordering.
    pub energy: f32,
    pub analysed: bool,
    pub plays: u32,
    /// Unix seconds of the last time a deck loaded it, 0 if never.
    pub last_played: u64,
    size: u64,
    modified: u64,
}

impl Track {
    pub fn new(path: PathBuf, title: &str) -> Self {
        Track { path, title: title.into(), ..Track::default() }
    }
    pub fn camelot(&self) -> String {
        self.key.map_or_else(|| "—".into(), |(pc, minor)| camelot(pc, minor))
    }
    pub fn label(&self) -> String {
        if self.artist.is_empty() { self.title.clone() } else { format!("{} – {}", self.artist, self.title) }
    }
}

/// Camelot wheel code ("8A" is A minor, "8B" is C major). Neighbouring numbers
/// are a fifth apart and mix harmonically; the letter swaps relative major/minor.
pub fn camelot(pc: u8, minor: bool) -> String {
    let major_pc = if minor { (pc as usize + 3) % 12 } else { pc as usize % 12 };
    let number = (major_pc * 7 % 12 + 7) % 12 + 1;
    format!("{}{}", number, if minor { 'A' } else { 'B' })
}

fn camelot_parts(key: (u8, bool)) -> (i32, bool) {
    let c = camelot(key.0, key.1);
    let minor = c.ends_with('A');
    (c[..c.len() - 1].parse().unwrap_or(0), minor)
}

/// 0..1: how harmonically safe it is to mix `b` over `a`.
pub fn key_compat(a: Option<(u8, bool)>, b: Option<(u8, bool)>) -> f32 {
    let (Some(a), Some(b)) = (a, b) else { return 0.35 };
    let ((na, ma), (nb, mb)) = (camelot_parts(a), camelot_parts(b));
    let step = {
        let d = (na - nb).rem_euclid(12);
        d.min(12 - d)
    };
    match (step, ma == mb) {
        (0, true) => 1.0,
        (0, false) => 0.9, // relative major/minor
        (1, true) => 0.85,
        (1, false) => 0.35,
        (2, true) => 0.55,
        _ => 0.0,
    }
}

/// 0..1: tempo closeness, treating half and double time as the same groove.
pub fn bpm_compat(a: f32, b: f32) -> f32 {
    if a <= 0.0 || b <= 0.0 {
        return 0.35;
    }
    let best = [b, b * 2.0, b * 0.5].into_iter().map(|x| ((x - a) / a).abs()).fold(f32::MAX, f32::min);
    (1.0 - best / 0.08).clamp(0.0, 1.0)
}

/// How well `other` follows `current` in a set, 0..1 (tempo weighs a little more than key).
pub fn compat(current: &Track, other: &Track) -> f32 {
    0.55 * bpm_compat(current.bpm, other.bpm) + 0.45 * key_compat(current.key, other.key)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Title,
    Artist,
    Bpm,
    Key,
    Energy,
    Recent,
    /// Best mix with the reference track first (needs `Query::reference`).
    Match,
}
impl Sort {
    pub const ALL: [Sort; 7] = [Sort::Title, Sort::Artist, Sort::Bpm, Sort::Key, Sort::Energy, Sort::Recent, Sort::Match];
    pub fn name(self) -> &'static str {
        ["TITLE", "ARTIST", "BPM", "KEY", "ENERGY", "RECENT", "MATCH"][Sort::ALL.iter().position(|s| *s == self).unwrap_or(0)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    /// Played before, newest first.
    History,
    /// Not analysed yet.
    New,
}

#[derive(Clone, Debug, Default)]
pub struct Query {
    pub text: String,
    pub sort: Sort,
    pub filter: Filter,
    /// Index into the library of the track on the deck we are mixing from.
    pub reference: Option<usize>,
    pub descending: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Library {
    pub tracks: Vec<Track>,
}

impl Library {
    /// Indices of the tracks to show, filtered, then sorted. Search matches every
    /// whitespace-separated word anywhere in artist, title or file name.
    pub fn view(&self, q: &Query) -> Vec<usize> {
        let words: Vec<String> = q.text.split_whitespace().map(|w| w.to_lowercase()).collect();
        let mut out: Vec<usize> = (0..self.tracks.len())
            .filter(|&i| {
                let t = &self.tracks[i];
                match q.filter {
                    Filter::All => {}
                    Filter::History if t.plays == 0 => return false,
                    Filter::New if t.analysed => return false,
                    _ => {}
                }
                if words.is_empty() {
                    return true;
                }
                let hay = format!("{} {} {}", t.artist, t.title, t.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()).to_lowercase();
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect();
        let reference = q.reference.and_then(|r| self.tracks.get(r));
        let key_of = |i: usize| self.tracks[i].key.map_or(99, |k| camelot_parts(k).0 * 2 + k.1 as i32);
        let cmp_f = |a: f32, b: f32| a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal);
        let sort = if q.filter == Filter::History { Sort::Recent } else { q.sort };
        out.sort_by(|&a, &b| {
            let (ta, tb) = (&self.tracks[a], &self.tracks[b]);
            let o = match sort {
                Sort::Title => ta.title.to_lowercase().cmp(&tb.title.to_lowercase()),
                Sort::Artist => ta.artist.to_lowercase().cmp(&tb.artist.to_lowercase()).then_with(|| ta.title.to_lowercase().cmp(&tb.title.to_lowercase())),
                Sort::Bpm => cmp_f(ta.bpm, tb.bpm),
                Sort::Key => key_of(a).cmp(&key_of(b)),
                Sort::Energy => cmp_f(ta.energy, tb.energy),
                Sort::Recent => tb.last_played.cmp(&ta.last_played),
                Sort::Match => match reference {
                    Some(r) => cmp_f(compat(r, tb), compat(r, ta)),
                    None => std::cmp::Ordering::Equal,
                },
            };
            let o = if q.descending && sort != Sort::Recent && sort != Sort::Match { o.reverse() } else { o };
            o.then_with(|| ta.path.cmp(&tb.path))
        });
        out
    }

    /// Merge a fresh scan into the library, keeping cached analysis for files that
    /// did not change and dropping files that are gone.
    pub fn merge_scan(&mut self, scanned: Vec<Track>) {
        let old: std::collections::HashMap<PathBuf, Track> = std::mem::take(&mut self.tracks).into_iter().map(|t| (t.path.clone(), t)).collect();
        self.tracks = scanned
            .into_iter()
            .map(|mut t| match old.get(&t.path) {
                Some(o) if o.size == t.size && o.modified == t.modified => Track { plays: o.plays, last_played: o.last_played, ..o.clone() },
                Some(o) => {
                    t.plays = o.plays;
                    t.last_played = o.last_played;
                    t
                }
                None => t,
            })
            .collect();
    }

    pub fn record_play(&mut self, path: &Path, now: u64) {
        if let Some(t) = self.tracks.iter_mut().find(|t| t.path == path) {
            t.plays += 1;
            t.last_played = now;
        }
    }

    pub fn apply_analysis(&mut self, path: &Path, bpm: f32, key: Option<(u8, bool)>, energy: f32) {
        if let Some(t) = self.tracks.iter_mut().find(|t| t.path == path) {
            if bpm > 0.0 {
                t.bpm = bpm;
            }
            t.key = key;
            t.energy = energy.clamp(0.0, 1.0);
            t.analysed = true;
        }
    }

    pub fn next_unanalysed(&self) -> Option<PathBuf> {
        self.tracks.iter().find(|t| !t.analysed).map(|t| t.path.clone())
    }

    pub fn load(file: &Path) -> Library {
        std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, file: &Path) -> Result<(), String> {
        use std::io::Write;
        let dir = file.parent().ok_or("Missing library folder")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = file.with_extension("tmp");
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        let mut w = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        w.write_all(&bytes).and_then(|_| w.sync_all()).map_err(|e| e.to_string())?;
        drop(w);
        std::fs::rename(tmp, file).map_err(|e| e.to_string())
    }
}

pub fn cache_file() -> PathBuf {
    crate::util::saves_dir().join("dj").join("library.json")
}

/// Read a track's tags without decoding it (fast; safe to do for thousands of files).
pub fn scan_track(path: &Path) -> Track {
    use symphonia::core::{formats::FormatOptions, meta::{MetadataOptions, MetadataRevision, StandardTagKey}, io::MediaSourceStream, probe::Hint};
    let meta = std::fs::metadata(path).ok();
    let mut t = Track {
        path: path.to_path_buf(),
        title: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        size: meta.as_ref().map_or(0, |m| m.len()),
        modified: meta.and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()),
        ..Track::default()
    };
    let Ok(file) = std::fs::File::open(path) else { return t };
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        hint.with_extension(&ext.to_ascii_lowercase());
    }
    let Ok(mut probed) = symphonia::default::get_probe().format(&hint, MediaSourceStream::new(Box::new(file), Default::default()), &FormatOptions::default(), &MetadataOptions::default()) else {
        return t;
    };
    let mut absorb = |rev: &MetadataRevision| {
        for tag in rev.tags() {
            let v = tag.value.to_string().trim().to_string();
            if v.is_empty() {
                continue;
            }
            match tag.std_key {
                Some(StandardTagKey::TrackTitle) => t.title = v,
                Some(StandardTagKey::Artist) | Some(StandardTagKey::AlbumArtist) if t.artist.is_empty() => t.artist = v,
                Some(StandardTagKey::Bpm) => {
                    if let Ok(b) = v.parse::<f32>() {
                        if (40.0..=250.0).contains(&b) {
                            t.bpm = b;
                        }
                    }
                }
                _ => {}
            }
        }
    };
    if let Some(m) = probed.metadata.get() {
        if let Some(r) = m.current() {
            absorb(r);
        }
    }
    if let Some(r) = probed.format.metadata().current() {
        absorb(r);
    }
    if let Some(p) = probed.format.default_track().map(|tr| &tr.codec_params) {
        if let (Some(n), Some(sr)) = (p.n_frames, p.sample_rate) {
            t.duration = n as f32 / sr as f32;
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str, bpm: f32, key: Option<(u8, bool)>) -> Track {
        Track { path: PathBuf::from(format!("{title}.wav")), title: title.into(), artist: artist.into(), bpm, key, analysed: true, ..Track::default() }
    }

    #[test]
    fn camelot_matches_the_published_wheel() {
        // C major 8B, G major 9B, A minor 8A, E minor 9A, F# minor 11A, Eb major 5B, C minor 5A
        assert_eq!(camelot(0, false), "8B");
        assert_eq!(camelot(7, false), "9B");
        assert_eq!(camelot(9, true), "8A");
        assert_eq!(camelot(4, true), "9A");
        assert_eq!(camelot(6, true), "11A");
        assert_eq!(camelot(3, false), "5B");
        assert_eq!(camelot(0, true), "5A");
        assert_eq!(camelot(11, false), "1B"); // B major wraps to 1
    }

    #[test]
    fn harmonic_compatibility_follows_the_wheel() {
        let am = Some((9, true)); // 8A
        assert_eq!(key_compat(am, am), 1.0);
        assert!(key_compat(am, Some((0, false))) > 0.85, "relative major 8B mixes");
        assert!(key_compat(am, Some((4, true))) > 0.8, "9A is a fifth up and mixes");
        assert!(key_compat(am, Some((6, false))) == 0.0, "8A to 2B clashes");
        assert!(key_compat(am, None) < 0.5, "unknown key is not a recommendation");
    }

    #[test]
    fn tempo_compatibility_accepts_half_and_double_time() {
        assert!(bpm_compat(124.0, 124.0) > 0.99);
        assert!(bpm_compat(124.0, 62.0) > 0.99);
        assert!(bpm_compat(124.0, 126.0) > 0.7);
        assert_eq!(bpm_compat(124.0, 140.0), 0.0);
    }

    #[test]
    fn search_filters_every_word_and_sorts() {
        let lib = Library { tracks: vec![track("Midnight Drive", "Nova", 124.0, Some((9, true))), track("Solar Flare", "Nova", 128.0, None), track("Low Tide", "Aqua", 90.0, Some((0, false)))] };
        let all = lib.view(&Query::default());
        assert_eq!(all.len(), 3);
        assert_eq!(lib.tracks[all[0]].title, "Low Tide");
        let q = Query { text: "nova flare".into(), ..Query::default() };
        assert_eq!(lib.view(&q), vec![1]);
        let by_bpm = lib.view(&Query { sort: Sort::Bpm, ..Query::default() });
        assert_eq!(by_bpm, vec![2, 0, 1]);
        let desc = lib.view(&Query { sort: Sort::Bpm, descending: true, ..Query::default() });
        assert_eq!(desc, vec![1, 0, 2]);
    }

    #[test]
    fn match_sort_puts_the_best_mix_first() {
        let lib = Library { tracks: vec![track("ref", "", 124.0, Some((9, true))), track("far", "", 150.0, Some((6, false))), track("near", "", 125.0, Some((4, true))), track("same", "", 124.0, Some((9, true)))] };
        let order = lib.view(&Query { sort: Sort::Match, reference: Some(0), ..Query::default() });
        assert_eq!(order[0], 0, "the reference matches itself best");
        assert_eq!(order[1], 3);
        assert_eq!(order[2], 2);
        assert_eq!(*order.last().unwrap(), 1);
    }

    #[test]
    fn history_lists_played_tracks_newest_first() {
        let mut lib = Library { tracks: vec![track("a", "", 0.0, None), track("b", "", 0.0, None), track("c", "", 0.0, None)] };
        lib.record_play(Path::new("a.wav"), 100);
        lib.record_play(Path::new("c.wav"), 200);
        let v = lib.view(&Query { filter: Filter::History, ..Query::default() });
        assert_eq!(v, vec![2, 0]);
    }

    #[test]
    fn rescan_keeps_analysis_for_unchanged_files_and_drops_missing() {
        let mut lib = Library { tracks: vec![track("a", "", 120.0, Some((0, false))), track("gone", "", 100.0, None)] };
        lib.tracks[0].plays = 3;
        let mut fresh = Track { path: PathBuf::from("a.wav"), title: "a".into(), ..Track::default() };
        fresh.size = lib.tracks[0].size;
        fresh.modified = lib.tracks[0].modified;
        lib.merge_scan(vec![fresh]);
        assert_eq!(lib.tracks.len(), 1);
        assert_eq!(lib.tracks[0].bpm, 120.0);
        assert_eq!(lib.tracks[0].plays, 3);
        // a changed file loses its analysis but keeps its play history
        let mut changed = Track { path: PathBuf::from("a.wav"), title: "a".into(), size: 9, ..Track::default() };
        changed.modified = 5;
        lib.merge_scan(vec![changed]);
        assert!(!lib.tracks[0].analysed);
        assert_eq!(lib.tracks[0].plays, 3);
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("rove-dj-lib-{}", std::process::id()));
        let file = dir.join("library.json");
        let lib = Library { tracks: vec![track("a", "x", 120.0, Some((2, true)))] };
        lib.save(&file).unwrap();
        let back = Library::load(&file);
        assert_eq!(back.tracks, lib.tracks);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn scan_reads_a_wav_without_tags() {
        let dir = std::env::temp_dir().join(format!("rove-dj-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Some Song.wav");
        let spec = hound::WavSpec { channels: 1, sample_rate: 8000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for _ in 0..16000 {
            w.write_sample(0i16).unwrap();
        }
        w.finalize().unwrap();
        let t = scan_track(&path);
        assert_eq!(t.title, "Some Song", "falls back to the file name");
        assert!((t.duration - 2.0).abs() < 0.05, "{}", t.duration);
        let _ = std::fs::remove_dir_all(dir);
    }
}
