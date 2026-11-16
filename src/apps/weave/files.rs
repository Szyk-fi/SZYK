//! Weave's files: eight save slots (JSON, per copy of the app, in `util::saves_dir`) beside an AUTO slot, and the WAV
//! export (rendered offline through the audio engine on a worker thread, never on the audio thread). The writing of the
//! WAV itself is the shared one Cairn and Runnel use (`studio::persist::write_wav_stereo`).

use super::engine::{render_offline, Shared};
use super::model::*;
use std::path::{Path, PathBuf};

/// The sample rate of an export.
pub const EXPORT_RATE: u32 = 48_000;
/// An export never runs longer than this many steps (about four minutes at 120 BPM).
pub const MAX_EXPORT_STEPS: usize = 2048;

/// Where one copy of the app keeps its slots: `saves/weave`, `saves/weave-2` for the second copy.
pub fn dir_for(key: &str) -> PathBuf {
    crate::util::saves_dir().join(key)
}

/// Slot 0 is AUTO (the last state, kept by the app); 1 to 8 are the player's.
pub fn slot_path(dir: &Path, slot: usize) -> PathBuf {
    if slot == 0 { dir.join("auto.json") } else { dir.join(format!("slot{}.json", slot.min(SLOTS))) }
}

pub fn save_to(dir: &Path, slot: usize, p: &Project) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(p).map_err(|e| e.to_string())?;
    // written beside, then renamed, so a power cut never leaves half a pattern in the slot
    let tmp = dir.join(format!(".slot{slot}.tmp"));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, slot_path(dir, slot)).map_err(|e| e.to_string())
}

pub fn load_from(dir: &Path, slot: usize) -> Result<Project, String> {
    let text = std::fs::read_to_string(slot_path(dir, slot)).map_err(|_| "NOTHING SAVED THERE".to_string())?;
    let mut p: Project = serde_json::from_str(&text).map_err(|_| "THAT FILE IS NOT A WEAVE PATTERN".to_string())?;
    p.sanitise();
    Ok(p)
}

/// A line that says what is in a slot, if anything is.
pub fn slot_summary(dir: &Path, slot: usize) -> Option<String> {
    load_from(dir, slot).ok().map(|p| format!("{} {}BPM {}H", p.key_name(), p.bpm, p.hits()))
}

/// A name that is safe as a file name.
pub fn file_stem(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '-' }).collect();
    let s = s.trim().to_string();
    if s.is_empty() { "Weave".into() } else { s }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Exported {
    pub path: PathBuf,
    pub seconds: f32,
    pub peak: f32,
    pub loops: usize,
}

/// How many steps `loops` loops of the pattern are: a loop is one full cycle of the track lengths.
pub fn export_steps(p: &Project, loops: usize) -> usize {
    (p.cycle_steps() * loops.max(1)).min(MAX_EXPORT_STEPS)
}

/// The sound of `loops` loops, rendered offline with a tail that lets the last notes ring out.
pub fn render_project(p: &Project, loops: usize, rate: u32) -> Vec<[f32; 2]> {
    let sh = Shared::new();
    let mut q = p.clone();
    q.sanitise();
    sh.publish(&q);
    render_offline(&sh, q.bpm as f32, export_steps(&q, loops), 2.5, rate as f32)
}

/// Renders the pattern and writes it as a stereo 24-bit WAV in `dir`.
pub fn export_wav(p: &Project, dir: &Path, loops: usize) -> Result<Exported, String> {
    let frames = render_project(p, loops, EXPORT_RATE);
    let path = dir.join(format!("{}.wav", file_stem(&format!("Weave {} {}", p.key_name(), p.bpm))));
    crate::apps::studio::persist::write_wav_stereo(&path, &frames, EXPORT_RATE)?;
    let peak = frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
    Ok(Exported { path, seconds: frames.len() as f32 / EXPORT_RATE as f32, peak, loops })
}
