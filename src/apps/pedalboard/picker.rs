//! The add-pedal picker's state that outlives a session: favourites and recently-added pedals, stored by id in
//! `picker.json` beside the board. Plus the filter order the chips and the hardware knob step through.

use serde_json::{json, Value};
use std::path::Path;

/// Filter indices: 0..=10 are the families in `Cat::ALL` order, then these three.
pub const F_ALL: usize = 11;
pub const F_FAV: usize = 12;
pub const F_RECENT: usize = 13;
pub const NFILT: usize = 14;
/// Order the chips are drawn (and the hardware knob steps) in.
pub const ORDER: [usize; NFILT] = [F_ALL, F_FAV, F_RECENT, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
pub const PER_PAGE: usize = 8;
pub const MAX_RECENT: usize = 12;

pub fn step_filter(cur: usize, d: i32) -> usize {
    let p = ORDER.iter().position(|&f| f == cur).unwrap_or(0) as i32;
    ORDER[(p + d).rem_euclid(NFILT as i32) as usize]
}

pub fn load(dir: &Path) -> (Vec<String>, Vec<String>) {
    let read = |v: &Value, k: &str| -> Vec<String> { v.get(k).and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default() };
    match std::fs::read_to_string(dir.join("picker.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        Some(v) => (read(&v, "favourites"), read(&v, "recent")),
        None => (Vec::new(), Vec::new()),
    }
}

pub fn save(dir: &Path, favs: &[String], recent: &[String]) {
    let text = match serde_json::to_string_pretty(&json!({ "favourites": favs, "recent": recent })) { Ok(t) => t, Err(_) => return };
    let _ = std::fs::create_dir_all(dir);
    let tmp = dir.join("picker.json.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, dir.join("picker.json"));
    }
}

/// Put `id` first in the recent list (no duplicates, at most `MAX_RECENT`).
pub fn touch_recent(recent: &mut Vec<String>, id: &str) {
    recent.retain(|r| r != id);
    recent.insert(0, id.to_string());
    recent.truncate(MAX_RECENT);
}

pub fn toggle(favs: &mut Vec<String>, id: &str) -> bool {
    if let Some(p) = favs.iter().position(|f| f == id) { favs.remove(p); false } else { favs.push(id.to_string()); true }
}
