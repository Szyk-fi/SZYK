//! Slicer's data: the slices of one clip, what each plays like, and which pad
//! plays which slice. Plain data and pure edits; the audio side gets a copy of
//! it through `engine::Shared::sync`.

use super::analysis::Found;
use serde::{Deserialize, Serialize};

pub const MAX_SLICES: usize = 128;
pub const PADS: usize = 128;
pub const BANK: usize = 16;
/// Shortest slice, frames (5 ms).
pub const MIN_SLICE: usize = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Plays to the end of the slice, whatever the key does.
    OneShot,
    /// Plays while the key is held, then releases.
    Gate,
    /// Loops start..end while held, then releases.
    Loop,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::OneShot => "ONE-SHOT",
            Mode::Gate => "GATE",
            Mode::Loop => "LOOP",
        }
    }
    pub fn step(self, d: i32) -> Mode {
        const ALL: [Mode; 3] = [Mode::OneShot, Mode::Gate, Mode::Loop];
        let i = ALL.iter().position(|m| *m == self).unwrap_or(0) as i32;
        ALL[(i + d).rem_euclid(3) as usize]
    }
    pub fn code(self) -> u8 {
        self as u8
    }
}

/// What a MIDI or keyboard note does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteMode {
    /// Note n plays the slice on pad n - base.
    Pads,
    /// Note n plays slice n - base, whatever the pads hold.
    Slices,
    /// Every note plays the selected slice, re-pitched so it sounds that note.
    Tuned,
}

impl NoteMode {
    pub fn name(self) -> &'static str {
        match self {
            NoteMode::Pads => "PADS",
            NoteMode::Slices => "SLICES",
            NoteMode::Tuned => "TUNED",
        }
    }
    pub fn step(self, d: i32) -> NoteMode {
        const ALL: [NoteMode; 3] = [NoteMode::Pads, NoteMode::Slices, NoteMode::Tuned];
        let i = ALL.iter().position(|m| *m == self).unwrap_or(0) as i32;
        ALL[(i + d).rem_euclid(3) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Assign {
    /// Pad k plays slice k.
    Order,
    /// Pads run from the lowest pitch to the highest; unpitched slices last.
    Pitch,
    /// Left as the player set them.
    Manual,
}

impl Assign {
    pub fn name(self) -> &'static str {
        match self {
            Assign::Order => "ORDER",
            Assign::Pitch => "PITCH",
            Assign::Manual => "MANUAL",
        }
    }
}

/// How one slice plays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tone {
    /// Semitones, -24..24.
    pub tune: f32,
    pub gain_db: f32,
    pub mode: Mode,
    pub reverse: bool,
    pub attack_ms: f32,
    pub decay_ms: f32,
    pub sustain: f32,
    pub release_ms: f32,
    /// 0 = none; slices in the same group cut each other off.
    pub choke: u8,
}

impl Default for Tone {
    fn default() -> Self {
        Tone { tune: 0.0, gain_db: 0.0, mode: Mode::OneShot, reverse: false, attack_ms: 2.0, decay_ms: 100.0, sustain: 1.0, release_ms: 20.0, choke: 0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slice {
    pub start: usize,
    pub end: usize,
    /// MIDI note number with cents in the fraction.
    pub pitch: Option<f32>,
    pub clarity: f32,
    pub tone: Tone,
}

impl Slice {
    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SliceSet {
    pub slices: Vec<Slice>,
    /// Slice index per pad, `PADS` long.
    pub pads: Vec<Option<usize>>,
    pub assign: Assign,
}

impl Default for SliceSet {
    fn default() -> Self {
        SliceSet { slices: Vec::new(), pads: vec![None; PADS], assign: Assign::Order }
    }
}

impl SliceSet {
    /// Replaces every slice with a fresh detection and deals the pads again.
    pub fn set_detected(&mut self, found: &[Found]) {
        self.slices = found
            .iter()
            .take(MAX_SLICES)
            .map(|f| Slice { start: f.start, end: f.end, pitch: f.pitch, clarity: f.clarity, tone: Tone::default() })
            .collect();
        if self.assign == Assign::Manual {
            self.assign = Assign::Order;
        }
        self.reassign();
    }

    /// Deals the pads again unless the player is placing them by hand.
    pub fn reassign(&mut self) {
        if self.assign != Assign::Manual {
            self.auto_assign(self.assign);
        }
    }

    /// Slice indices in the order a mode would put them on the pads.
    pub fn deal_order(&self, mode: Assign) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.slices.len()).collect();
        if mode == Assign::Pitch {
            idx.sort_by(|a, b| {
                let (pa, pb) = (self.slices[*a].pitch, self.slices[*b].pitch);
                match (pa, pb) {
                    (Some(x), Some(y)) => x.partial_cmp(&y).unwrap().then(a.cmp(b)),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => a.cmp(b),
                }
            });
        }
        idx
    }

    pub fn auto_assign(&mut self, mode: Assign) {
        self.assign = mode;
        self.pads = vec![None; PADS];
        if mode == Assign::Manual {
            return;
        }
        for (pad, slice) in self.deal_order(mode).into_iter().take(PADS).enumerate() {
            self.pads[pad] = Some(slice);
        }
    }

    pub fn assign_pad(&mut self, pad: usize, slice: usize) {
        if pad < PADS && slice < self.slices.len() {
            self.pads[pad] = Some(slice);
            self.assign = Assign::Manual;
        }
    }

    pub fn clear_pad(&mut self, pad: usize) {
        if pad < PADS {
            self.pads[pad] = None;
            self.assign = Assign::Manual;
        }
    }

    pub fn swap_pads(&mut self, a: usize, b: usize) {
        if a < PADS && b < PADS {
            self.pads.swap(a, b);
            self.assign = Assign::Manual;
        }
    }

    pub fn pads_of(&self, slice: usize) -> Vec<usize> {
        self.pads.iter().enumerate().filter(|(_, s)| **s == Some(slice)).map(|(p, _)| p).collect()
    }

    pub fn slice_at(&self, frame: usize) -> Option<usize> {
        self.slices.iter().position(|s| frame >= s.start && frame < s.end)
    }

    /// The slice whose body holds `frame`, else the nearest one.
    pub fn nearest_slice(&self, frame: usize) -> Option<usize> {
        self.slice_at(frame).or_else(|| {
            (0..self.slices.len()).min_by_key(|i| {
                let s = &self.slices[*i];
                if frame < s.start { s.start - frame } else { frame - s.end }
            })
        })
    }

    fn remap(&mut self, f: impl Fn(usize) -> Option<usize>) {
        for p in &mut self.pads {
            *p = p.and_then(&f);
        }
    }

    /// Cuts the slice holding `at` in two. Returns the right half's index.
    pub fn split(&mut self, at: usize) -> Option<usize> {
        let i = self.slice_at(at)?;
        let s = &self.slices[i];
        if at < s.start + MIN_SLICE || at + MIN_SLICE > s.end || self.slices.len() >= MAX_SLICES {
            return None;
        }
        let mut right = s.clone();
        right.start = at;
        right.pitch = None;
        self.slices[i].end = at;
        self.slices[i].pitch = None;
        self.slices.insert(i + 1, right);
        self.remap(|p| Some(if p > i { p + 1 } else { p }));
        self.reassign();
        Some(i + 1)
    }

    /// Joins slice `i` and the one after it.
    pub fn merge(&mut self, i: usize) -> bool {
        if i + 1 >= self.slices.len() {
            return false;
        }
        let gone = self.slices.remove(i + 1);
        self.slices[i].end = gone.end;
        self.slices[i].pitch = None;
        self.remap(|p| if p == i + 1 { None } else if p > i + 1 { Some(p - 1) } else { Some(p) });
        self.reassign();
        true
    }

    pub fn delete(&mut self, i: usize) -> bool {
        if i >= self.slices.len() {
            return false;
        }
        self.slices.remove(i);
        self.remap(|p| if p == i { None } else if p > i { Some(p - 1) } else { Some(p) });
        self.reassign();
        true
    }

    /// Moves one edge of slice `i`. A boundary shared with the neighbour moves
    /// both together; an edge that is not shared moves alone. Returns where it landed.
    pub fn move_edge(&mut self, i: usize, edge: Edge, to: usize, clip_len: usize) -> usize {
        let n = self.slices.len();
        if i >= n {
            return to;
        }
        match edge {
            Edge::Start => {
                let prev = if i > 0 { Some(i - 1) } else { None };
                let shared = prev.is_some_and(|p| self.slices[p].end == self.slices[i].start);
                let lo = prev.map_or(0, |p| if shared { self.slices[p].start + MIN_SLICE } else { self.slices[p].start + MIN_SLICE });
                let hi = self.slices[i].end.saturating_sub(MIN_SLICE).max(lo);
                let to = to.clamp(lo, hi);
                if let Some(p) = prev {
                    if shared || self.slices[p].end > to {
                        self.slices[p].end = to;
                        self.slices[p].pitch = None;
                    }
                }
                self.slices[i].start = to;
                self.slices[i].pitch = None;
                to
            }
            Edge::End => {
                let next = if i + 1 < n { Some(i + 1) } else { None };
                let shared = next.is_some_and(|q| self.slices[q].start == self.slices[i].end);
                let lo = self.slices[i].start + MIN_SLICE;
                let hi = match next {
                    Some(q) if shared => self.slices[q].end.saturating_sub(MIN_SLICE),
                    Some(q) => self.slices[q].start,
                    None => clip_len,
                }
                .max(lo);
                let to = to.clamp(lo, hi);
                if let (Some(q), true) = (next, shared) {
                    self.slices[q].start = to;
                    self.slices[q].pitch = None;
                }
                self.slices[i].end = to;
                self.slices[i].pitch = None;
                to
            }
        }
    }

    /// The edge nearest `frame` within `tolerance` frames, if any.
    pub fn nearest_edge(&self, frame: usize, tolerance: usize) -> Option<(usize, Edge)> {
        let mut best: Option<(usize, usize, Edge)> = None;
        for (i, s) in self.slices.iter().enumerate() {
            for (e, pos) in [(Edge::Start, s.start), (Edge::End, s.end)] {
                let d = pos.abs_diff(frame);
                // A shared boundary is the start of the next slice: one handle, not two.
                if e == Edge::End && self.slices.get(i + 1).is_some_and(|q| q.start == s.end) {
                    continue;
                }
                if d <= tolerance && best.is_none_or(|b| d < b.0) {
                    best = Some((d, i, e));
                }
            }
        }
        best.map(|(_, i, e)| (i, e))
    }
}

// ---------------------------------------------------------------------------
// Saving

/// Which audio the slices belong to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipRef {
    /// Relative to the saves folder when the clip lives there, else absolute.
    pub path: String,
    pub name: String,
    pub frames: usize,
    /// FNV-1a over the samples as 16-bit, to notice a replaced file.
    pub digest: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sensitivity: f32,
    pub min_len_ms: f32,
    pub poly: usize,
    pub note_mode: NoteMode,
    pub base_note: u8,
    /// Play a stereo file in stereo (the slices are still cut on the mono mix of it).
    pub stereo: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { sensitivity: 0.5, min_len_ms: 60.0, poly: 8, note_mode: NoteMode::Pads, base_note: 36, stereo: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub version: u32,
    pub clip: ClipRef,
    pub set: SliceSet,
    pub settings: Settings,
}

pub const SAVE_VERSION: u32 = 1;

pub fn digest(data: &[f32]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for x in data {
        let q = (x.clamp(-1.0, 1.0) * 32767.0) as i16 as u16;
        for b in q.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}
