//! Projects on the SD card: `<saves>/loom/project-N.json` (eight slots) and an
//! `autosave.json` the app writes a moment after every change and reads at
//! start. `PORTAMAX_SAVES_DIR` moves the folder (the convention of every other
//! app's saves), so tests and renders never touch the player's own files.
//! Writes are atomic (temp file, then rename).

use super::model::Project;
use std::path::{Path, PathBuf};

pub const SLOTS: usize = 8;

pub fn dir() -> PathBuf {
    let root = std::env::var_os("PORTAMAX_SAVES_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves")));
    root.join("loom")
}

pub fn slot_file(slot: usize) -> String {
    format!("project-{}.json", slot.clamp(1, SLOTS))
}

pub const AUTOSAVE: &str = "autosave.json";

pub fn save_to(dir: &Path, name: &str, p: &Project) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string(p).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{name}.tmp"));
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join(name)).map_err(|e| e.to_string())
}

pub fn load_from(dir: &Path, name: &str) -> Result<Project, String> {
    let text = std::fs::read_to_string(dir.join(name)).map_err(|e| e.to_string())?;
    let mut p: Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    p.normalise();
    Ok(p)
}

pub fn exists(slot: usize) -> bool {
    dir().join(slot_file(slot)).exists()
}

#[cfg(test)]
mod tests {
    use super::super::model::*;
    use super::*;

    #[test]
    fn a_project_round_trips_through_a_file() {
        let d = std::env::temp_dir().join(format!("loom-persist-{}", std::process::id()));
        let mut p = Project::default();
        p.tracks[5].pats[7].notes.push(Note::new(96, 48, 64, 90));
        p.tracks[5].pats[7].len = 24;
        p.song.push(SongStep { section: 3, bars: 8 });
        save_to(&d, &slot_file(2), &p).unwrap();
        let q = load_from(&d, &slot_file(2)).unwrap();
        assert_eq!(p, q);
        assert!(load_from(&d, "nothing.json").is_err());
        std::fs::remove_dir_all(&d).ok();
    }
}
