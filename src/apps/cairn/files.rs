//! Cairn's files: project slots (JSON, per copy of the app) and the WAV export (rendered offline through the audio
//! engine on a worker thread, never on the audio thread).

use super::engine::{render_offline, Shared};
use super::model::*;
use std::path::{Path, PathBuf};

pub const SLOTS: usize = 5;
/// The sample rate of an export.
pub const EXPORT_RATE: u32 = 48_000;

/// Where one copy of the app keeps its slots: `saves/cairn`, `saves/cairn-2` for the second copy.
pub fn dir_for(key: &str) -> PathBuf {
    crate::util::saves_dir().join(key)
}

pub fn slot_path(dir: &Path, slot: usize) -> PathBuf {
    if slot == 0 { dir.join("auto.json") } else { dir.join(format!("slot{slot}.json")) }
}

pub fn save_to(dir: &Path, slot: usize, p: &Project) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(p).map_err(|e| e.to_string())?;
    // written beside, then renamed, so a power cut never leaves half a project in the slot
    let tmp = dir.join(format!(".slot{slot}.tmp"));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, slot_path(dir, slot)).map_err(|e| e.to_string())
}

pub fn load_from(dir: &Path, slot: usize) -> Result<Project, String> {
    let text = std::fs::read_to_string(slot_path(dir, slot)).map_err(|_| "NOTHING SAVED THERE".to_string())?;
    let mut p: Project = serde_json::from_str(&text).map_err(|_| "THAT FILE IS NOT A CAIRN PROJECT".to_string())?;
    p.sanitise();
    Ok(p)
}

/// The project's name in a slot, if there is one.
pub fn slot_name(dir: &Path, slot: usize) -> Option<String> {
    load_from(dir, slot).ok().map(|p| p.name)
}

/// A name that is safe as a file name.
pub fn file_stem(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '-' }).collect();
    let s = s.trim().to_string();
    if s.is_empty() { "Cairn".into() } else { s }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Exported {
    pub path: PathBuf,
    pub seconds: f32,
    pub peak: f32,
}

/// The sound of the whole song (or the loop four times when there is no song), rendered offline.
pub fn render_project(p: &Project, rate: u32) -> Vec<[f32; 2]> {
    let sh = Shared::new();
    let mut q = p.clone();
    q.sanitise();
    let song = !q.blocks.is_empty();
    q.song_mode = song;
    sh.publish(&q);
    let steps = if song { q.song_steps() } else { q.steps() * 4 };
    render_offline(&sh, q.bpm, steps, 2.5, rate as f32)
}

/// Renders the project and writes it as a stereo 24-bit WAV in `dir`.
pub fn export_wav(p: &Project, dir: &Path) -> Result<Exported, String> {
    let frames = render_project(p, EXPORT_RATE);
    let path = dir.join(format!("{}.wav", file_stem(&p.name)));
    crate::apps::studio::persist::write_wav_stereo(&path, &frames, EXPORT_RATE)?;
    let peak = frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
    Ok(Exported { path, seconds: frames.len() as f32 / EXPORT_RATE as f32, peak })
}
