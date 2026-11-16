//! Tidepool's one file: how far this copy of the app has got (`Progress`), kept as JSON in `saves/tidepool` (or
//! `tidepool-2` for a second copy). Written beside and renamed, so a power cut never leaves half a file.

use super::model::Progress;
use std::path::{Path, PathBuf};

pub fn dir_for(key: &str) -> PathBuf {
    crate::util::saves_dir().join(key)
}

pub fn path_in(dir: &Path) -> PathBuf {
    dir.join("progress.json")
}

pub fn save_to(dir: &Path, p: &Progress) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(p).map_err(|e| e.to_string())?;
    let tmp = dir.join(".progress.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path_in(dir)).map_err(|e| e.to_string())
}

/// What was saved, cleaned up (a hand-edited or damaged file can never give a level above the top).
pub fn load_from(dir: &Path) -> Option<Progress> {
    let text = std::fs::read_to_string(path_in(dir)).ok()?;
    let p: Progress = serde_json::from_str(&text).ok()?;
    Some(p.sanitised())
}
