//! The DJ screen's side of the worker: the music library, loading tracks
//! off the render thread, and what each deck shows (waveforms, times).
//! The audio itself is the `dj` app in the open set (rove-audio dj).
use crate::{decode, messages::DeckView, space::Space};
use rove_runtime::{
    app_host::{Host, Id},
    dj_app::{
        self,
        dj::{
            self,
            analysis::{self, Analysis},
        },
    },
};
use rove_sdk::media::Track;
use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
};

pub const APP: &str = dj_app::ID;
/// Points in the whole-track overview strip.
pub const OVERVIEW: usize = 240;
/// Points and seconds in the zoomed waveform around the play head.
pub const ZOOM: usize = 400;
pub const ZOOM_SECONDS: f32 = 8.0;

/// The DJ app in the set, when there is one.
pub fn app(host: &Host, space: &Space) -> Option<Id> {
    space
        .modules()
        .iter()
        .map(|m| m.id)
        .find(|&id| host.instances().any(|(i, p, ..)| i == id && p.id() == APP))
}

/// Where music comes from: $ROVE_MUSIC, else ~/Music.
pub fn music_dir() -> PathBuf {
    std::env::var_os("ROVE_MUSIC")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Music")))
        .unwrap_or_else(|| PathBuf::from("Music"))
}

/// Playable files under `dir`, two folders deep, sorted by name: (title,
/// path). Every type `decode` reads: WAV, MP3, AAC/M4A, ALAC, FLAC, AIFF, Ogg.
pub fn library(dir: &Path) -> Vec<(String, PathBuf)> {
    fn walk(dir: &Path, depth: u8, out: &mut Vec<(String, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && depth > 0 {
                walk(&path, depth - 1, out);
            } else if decode::playable(&path) {
                let title = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                out.push((title, path));
            }
            if out.len() >= 2000 {
                return;
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, 2, &mut out);
    out.sort_by_key(|a| a.0.to_lowercase());
    out
}

struct Loaded {
    deck: usize,
    title: String,
    result: Result<(Arc<Track>, Analysis), String>,
}

#[derive(Default)]
struct Info {
    title: String,
    track: Option<Arc<Track>>,
    /// Low, mid and high energy per analysis hop, the whole track.
    bands: [Vec<f32>; 3],
    hop: f32,
    overview: [Vec<f32>; 3],
    key: String,
    /// Beat length in track seconds at the track's own tempo; 0 without a grid.
    period: f32,
}

pub struct Decks {
    info: [Info; dj::DECKS],
    sender: mpsc::Sender<Loaded>,
    loaded: mpsc::Receiver<Loaded>,
    pub loading: [bool; dj::DECKS],
}

impl Default for Decks {
    fn default() -> Self {
        let (sender, loaded) = mpsc::channel();
        Self {
            info: Default::default(),
            sender,
            loaded,
            loading: [false; dj::DECKS],
        }
    }
}

impl Decks {
    /// Read and analyse a file on its own thread; `poll` hands it over.
    pub fn request(&mut self, deck: usize, path: PathBuf) {
        if deck >= dj::DECKS {
            return;
        }
        self.loading[deck] = true;
        let sender = self.sender.clone();
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        std::thread::spawn(move || {
            let result = decode::read(&path)
                .map_err(|e| format!("{title}: {e}"))
                .and_then(|track| {
                    let analysis = analysis::analyze(&track)
                        .ok_or_else(|| format!("{title}: too short to play"))?;
                    Ok((Arc::new(track), analysis))
                });
            let _ = sender.send(Loaded {
                deck,
                title,
                result,
            });
        });
    }

    /// Give finished loads to the DJ app. Called between blocks.
    pub fn poll(&mut self, host: &mut Host, app: Option<Id>) -> Option<String> {
        let mut error = None;
        while let Ok(done) = self.loaded.try_recv() {
            self.loading[done.deck] = false;
            match (done.result, app) {
                (Ok((track, analysis)), Some(id)) => {
                    match host.load(id, done.deck as u32, Arc::clone(&track)) {
                        Ok(_old) => {
                            if let Some(grid) = &analysis.grid {
                                let at = |what| dj_app::command(done.deck as u32, what);
                                let _ = host.command(id, at(dj::ANCHOR), grid.anchor as f32);
                                let _ = host.command(id, at(dj::BPM), grid.bpm as f32);
                            }
                            self.info[done.deck] = Info {
                                title: done.title,
                                overview: analysis.bands.clone().map(|b| overview(&b)),
                                bands: analysis.bands,
                                hop: analysis.hop_seconds as f32,
                                key: analysis
                                    .key
                                    .as_ref()
                                    .map(analysis::camelot)
                                    .unwrap_or_default(),
                                period: analysis
                                    .grid
                                    .as_ref()
                                    .filter(|g| g.bpm > 0.0)
                                    .map_or(0.0, |g| (60.0 / g.bpm) as f32),
                                track: Some(track),
                            };
                        }
                        Err(e) => error = Some(format!("load: {e:?}")),
                    }
                }
                (Ok(_), None) => error = Some("no DJ app in this set".into()),
                (Err(e), _) => error = Some(e),
            }
        }
        error
    }

    pub fn view(&self, host: &Host, app: Id) -> Vec<DeckView> {
        (0..dj::DECKS)
            .map(|d| {
                let info = &self.info[d];
                let report = |what| {
                    host.report(app, dj_app::command(d as u32, what))
                        .unwrap_or(0.0)
                };
                let control =
                    |key: String| host.state(app).and_then(|s| s.get(&key)).unwrap_or(0.0);
                let side = if d == 0 { "a" } else { "b" };
                let position = report(dj::POSITION);
                let beat = host.report(app, dj_app::command(d as u32, dj::BEAT));
                let bpm = host
                    .report(app, dj_app::command(d as u32, dj::BPM_NOW))
                    .unwrap_or(0.0);
                DeckView {
                    title: info.title.clone(),
                    loaded: report(dj::LOADED) > 0.5,
                    loading: self.loading[d],
                    playing: report(dj::PLAYING) > 0.5,
                    position,
                    duration: report(dj::DURATION),
                    cue: report(dj::CUE_POINT),
                    looping: report(dj::LOOPING) > 0.5,
                    peak: report(dj::PEAK),
                    tempo: report(dj::TEMPO_NOW),
                    bpm,
                    key: info.key.clone(),
                    synced: report(dj::SYNCED) > 0.5,
                    loop_beats: report(dj::LOOP_BEATS),
                    beat,
                    beat_lines: match (beat, info.track.as_ref()) {
                        (Some(beat), Some(_)) if bpm > 0.0 => {
                            // Beat length in track seconds at the track's own tempo.
                            let base = bpm / (1.0 + report(dj::TEMPO_NOW) / 100.0);
                            beat_lines(beat, 60.0 / base)
                        }
                        _ => Vec::new(),
                    },
                    eq: [
                        control(format!("high_{side}")),
                        control(format!("mid_{side}")),
                        control(format!("low_{side}")),
                    ],
                    filter: control(format!("filter_{side}")),
                    fader: control(format!("fader_{side}")),
                    hot: std::array::from_fn(|n| {
                        host.report(app, dj_app::command(d as u32, dj::HOT_CUE_AT + n as u32))
                    }),
                    period: info.period,
                    chop: host.report(app, dj_app::command(d as u32, dj::CHOP_START)),
                    slice_now: report(dj::SLICE_NOW) as u8,
                    slice_held: report(dj::SLICE_HELD) as u8,
                    chop_bands: match host.report(app, dj_app::command(d as u32, dj::CHOP_START)) {
                        Some(start) => info
                            .bands
                            .each_ref()
                            .map(|b| beats(b, info.hop, start, info.period)),
                        None => Default::default(),
                    },
                    overview: info.overview.clone(),
                    zoom: info.bands.each_ref().map(|b| zoom(b, info.hop, position)),
                }
            })
            .collect()
    }
}

/// The loudest value in each of the 16 beats from `start` (seconds), for
/// the chop pads and slice strip.
fn beats(values: &[f32], hop: f32, start: f32, period: f32) -> Vec<f32> {
    if hop <= 0.0 || period <= 0.0 {
        return Vec::new();
    }
    (0..usize::from(dj::SLICES))
        .map(|k| {
            let a = ((start + k as f32 * period) / hop).max(0.0) as usize;
            let b = (((start + (k + 1) as f32 * period) / hop) as usize).max(a + 1);
            values
                .get(a.min(values.len())..b.min(values.len()))
                .unwrap_or(&[])
                .iter()
                .copied()
                .fold(0.0, f32::max)
        })
        .collect()
}

fn overview(fine: &[f32]) -> Vec<f32> {
    if fine.is_empty() {
        return Vec::new();
    }
    (0..OVERVIEW)
        .map(|p| {
            let a = p * fine.len() / OVERVIEW;
            let b = ((p + 1) * fine.len() / OVERVIEW).max(a + 1).min(fine.len());
            fine[a..b].iter().copied().fold(0.0, f32::max)
        })
        .collect()
}

/// ZOOM points over ZOOM_SECONDS centred on the play head, from values
/// `hop` seconds apart; before the start and after the end is silence.
fn zoom(values: &[f32], hop: f32, position: f32) -> Vec<f32> {
    if hop <= 0.0 {
        return Vec::new();
    }
    let per_second = 1.0 / hop;
    let first = (position - ZOOM_SECONDS / 2.0) * per_second;
    let step = ZOOM_SECONDS * per_second / ZOOM as f32;
    (0..ZOOM)
        .map(|p| {
            let a = first + p as f32 * step;
            let b = a + step;
            let (a, b) = (
                a.floor() as isize,
                (b.ceil() as isize).max(a.floor() as isize + 1),
            );
            (a..b)
                .filter_map(|i| usize::try_from(i).ok().and_then(|i| values.get(i)))
                .copied()
                .fold(0.0, f32::max)
        })
        .collect()
}

/// Beat lines in the zoomed view: (0..1 across, is a bar line), from the
/// head's beat position and the beat length in track seconds.
fn beat_lines(beat: f32, period: f32) -> Vec<(f32, bool)> {
    if period <= 0.0 {
        return Vec::new();
    }
    let half = ZOOM_SECONDS / 2.0 / period;
    let first = (beat - half).ceil() as i64;
    let last = (beat + half).floor() as i64;
    (first..=last)
        .map(|b| {
            let x = 0.5 + (b as f32 - beat) * period / ZOOM_SECONDS;
            (x, b.rem_euclid(4) == 0)
        })
        .collect()
}
