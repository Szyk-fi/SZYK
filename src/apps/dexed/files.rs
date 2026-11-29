//! Dexed's files, all plain DX7 SysEx or text, all written beside and renamed so a power cut never leaves half a file.
//!
//! In `saves/dexed` (or `dexed-2` for a second copy):
//!   `my_voices.syx`   the player's own bank, a standard 32-voice bulk dump
//!   `edit.syx`        the edit buffer as a single-voice dump, and `edit.txt` saying where it was loaded from
//!   `favs.txt`        favourite voices, one `bank<TAB>voice name` per line
//!   `export/`         what EXPORT writes (`.syx`, readable by a DX7 or any DX7 editor)
//!   `inbox/`          drop `.syx` files here and IMPORT shows each as a bank
//! Every reader copes with a missing, damaged or hand-edited file by returning nothing.

use super::voice::*;
use std::path::{Path, PathBuf};

pub const MAX_USER: usize = 32;

pub fn dir_for(key: &str) -> PathBuf {
    crate::util::saves_dir().join(key)
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

pub fn load_user_bank(dir: &Path) -> Vec<Dx7Voice> {
    let mut v: Vec<Dx7Voice> = std::fs::read(dir.join("my_voices.syx")).map(|b| parse_syx(&b)).unwrap_or_default();
    v.truncate(MAX_USER);
    // A bank file always holds 32 voices; the empty slots written as padding are not voices of mine.
    let blank = Dx7Voice::init();
    while v.last().is_some_and(|l| *l == blank) {
        v.pop();
    }
    v
}

pub fn save_user_bank(dir: &Path, voices: &[Dx7Voice]) -> Result<(), String> {
    write_atomic(&dir.join("my_voices.syx"), &bulk_dump(voices))
}

/// The edit buffer, and the bank name and voice number it was loaded from.
pub fn load_edit(dir: &Path) -> Option<(Dx7Voice, Option<(String, usize)>)> {
    let v = parse_syx(&std::fs::read(dir.join("edit.syx")).ok()?).into_iter().next()?;
    let at = std::fs::read_to_string(dir.join("edit.txt")).ok().and_then(|t| {
        let mut l = t.lines();
        let bank = l.next()?.to_string();
        let idx = l.next()?.trim().parse().ok()?;
        Some((bank, idx))
    });
    Some((v, at))
}

pub fn save_edit(dir: &Path, v: &Dx7Voice, at: &(String, usize)) -> Result<(), String> {
    write_atomic(&dir.join("edit.syx"), &single_dump(v))?;
    write_atomic(&dir.join("edit.txt"), format!("{}\n{}\n", at.0, at.1).as_bytes())
}

pub fn load_favs(dir: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(dir.join("favs.txt"))
        .map(|t| t.lines().filter_map(|l| l.split_once('\t').map(|(a, b)| (a.to_string(), b.to_string()))).collect())
        .unwrap_or_default()
}

pub fn save_favs(dir: &Path, favs: &[(String, String)]) -> Result<(), String> {
    let t: String = favs.iter().map(|(a, b)| format!("{a}\t{b}\n")).collect();
    write_atomic(&dir.join("favs.txt"), t.as_bytes())
}

/// A file name made of letters, digits and underscores.
pub fn safe_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let n = n.trim_matches('_').to_string();
    if n.is_empty() {
        "VOICE".into()
    } else {
        n
    }
}

pub fn export_dir(dir: &Path) -> PathBuf {
    dir.join("export")
}

pub fn inbox_dir(dir: &Path) -> PathBuf {
    dir.join("inbox")
}

/// A free file name in `dir`: `NAME.syx`, then `NAME_2.syx` and so on, so an export never overwrites an older one.
pub fn free_path(dir: &Path, stem: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.syx"));
    if !first.exists() {
        return first;
    }
    (2..1000).map(|i| dir.join(format!("{stem}_{i}.syx"))).find(|p| !p.exists()).unwrap_or(first)
}

/// The theme the player chose (true = dark), if they chose one; `None` follows the system.
pub fn load_theme(dir: &Path) -> Option<bool> {
    match std::fs::read_to_string(dir.join("theme.txt")).ok()?.trim() {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    }
}

pub fn save_theme(dir: &Path, dark: bool) -> Result<(), String> {
    write_atomic(&dir.join("theme.txt"), if dark { b"dark\n" } else { b"light\n" })
}

/// The system's appearance: dark when macOS (or `PORTAMAX_THEME=dark`) says so. Light anywhere it cannot tell.
pub fn system_dark() -> bool {
    if let Ok(v) = std::env::var("PORTAMAX_THEME") {
        return v.eq_ignore_ascii_case("dark");
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(o) = std::process::Command::new("defaults").args(["read", "-g", "AppleInterfaceStyle"]).output() {
            return String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("dark");
        }
    }
    false
}
