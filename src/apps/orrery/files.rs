//! ORRERY's one file: the music as it is, the kept moments and where the focus was, as JSON in `saves/orrery` (or
//! `orrery-2` for a second copy). Written beside and renamed, so a power cut never leaves half a file. A file that is
//! damaged, hand-edited or from another version is read as far as it makes sense and never panics.

use super::model::Save;
use std::path::{Path, PathBuf};

pub fn dir_for(key: &str) -> PathBuf {
    crate::util::saves_dir().join(key)
}

pub fn path_in(dir: &Path) -> PathBuf {
    dir.join("orrery.json")
}

pub fn save_text(dir: &Path, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(".orrery.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path_in(dir)).map_err(|e| e.to_string())
}

pub fn save_to(dir: &Path, s: &Save) -> Result<(), String> {
    save_text(dir, &s.to_text())
}

pub fn load_from(dir: &Path) -> Option<Save> {
    let text = std::fs::read_to_string(path_in(dir)).ok()?;
    Save::parse(&text)
}
