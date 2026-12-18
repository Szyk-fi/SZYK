//! The DJ screen's side of the worker: the music library, loading tracks
//! off the render thread, and what each deck shows (waveforms, times).
//! The audio itself is the `dj` app in the open set (rove-audio dj).
use crate::{messages::DeckView, space::Space};
use rove_runtime::{
    app_host::{Host, Id},
    dj_app::{self, dj},
    track_file,
};
use rove_sdk::media::Track;
use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
};

pub const APP: &str = dj_app::ID;
/// Frames per fine peak: 256 at 44.1 kHz is 5.8 ms, finer than a 1/16
/// note at any tempo, so the zoomed waveform still shows each kick.
const FINE: usize = 256;
/// Points in the whole-track overview strip.
pub const OVERVIEW: usize = 240;
/// Points and seconds in the zoomed waveform around the play head.
pub const ZOOM: usize = 200;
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
/// path). WAV only until a decoder for compressed formats is added.
pub fn library(dir: &Path) -> Vec<(String, PathBuf)> {
    fn walk(dir: &Path, depth: u8, out: &mut Vec<(String, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && depth > 0 {
                walk(&path, depth - 1, out);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
            {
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
    result: Result<(Arc<Track>, Vec<f32>), String>,
}

#[derive(Default)]
struct Info {
    title: String,
    track: Option<Arc<Track>>,
    /// Peak per FINE frames, the whole track.
    fine: Vec<f32>,
    overview: Vec<f32>,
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
            let result = track_file::read(&path)
                .map_err(|e| format!("{title}: {e:?}"))
                .map(|track| {
                    let fine = peaks(&track);
                    (Arc::new(track), fine)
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
                (Ok((track, fine)), Some(id)) => {
                    match host.load(id, done.deck as u32, Arc::clone(&track)) {
                        Ok(_old) => {
                            self.info[done.deck] = Info {
                                title: done.title,
                                overview: overview(&fine),
                                fine,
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
                    tempo: control(format!("tempo_{side}")),
                    eq: [
                        control(format!("high_{side}")),
                        control(format!("mid_{side}")),
                        control(format!("low_{side}")),
                    ],
                    filter: control(format!("filter_{side}")),
                    fader: control(format!("fader_{side}")),
                    overview: info.overview.clone(),
                    zoom: info
                        .track
                        .as_ref()
                        .map_or_else(Vec::new, |t| zoom(&info.fine, t.rate(), position)),
                }
            })
            .collect()
    }
}

/// The loudest sample in every FINE frames.
fn peaks(track: &Track) -> Vec<f32> {
    let n = track.len();
    (0..n.div_ceil(FINE))
        .map(|b| {
            (b * FINE..((b + 1) * FINE).min(n))
                .map(|i| {
                    let [l, r] = track.frame(i as isize);
                    l.abs().max(r.abs())
                })
                .fold(0.0f32, f32::max)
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

/// ZOOM points over ZOOM_SECONDS centred on the play head; before the
/// start and after the end is silence.
fn zoom(fine: &[f32], rate: u32, position: f32) -> Vec<f32> {
    let per_second = rate as f32 / FINE as f32;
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
                .filter_map(|i| usize::try_from(i).ok().and_then(|i| fine.get(i)))
                .copied()
                .fold(0.0, f32::max)
        })
        .collect()
}
