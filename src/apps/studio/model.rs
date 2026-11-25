//! The Studio's document: project, tracks, scenes, clips. Pure data with no
//! audio or UI in it, so every rule here is unit-tested headless.
//!
//! Positions are in beats (quarter notes). A clip's own time starts at 0 at
//! its first beat. The audio engine never reads this structure: it gets
//! immutable snapshots (`Arc`) of clips through a lock-free queue, so editing
//! here is always safe while the transport runs.

use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const TRACKS: usize = 8;
pub const SCENES: usize = 16;
/// Most notes one MIDI clip holds (the record take is pre-sized to this).
pub const MAX_NOTES: usize = 512;
/// Most clips on one arrangement lane.
pub const MAX_ARR: usize = 64;
/// Longest clip, in bars.
pub const MAX_CLIP_BARS: u32 = 16;
pub const FORMAT: u32 = 1;

fn four() -> u8 {
    4
}

/// Track colours (0xRRGGBB), the same eight used for pads and clips.
pub const PALETTE: [u32; 8] = [0xFF5A5A, 0xFFA21F, 0xFFDA8A, 0x7BE07B, 0x4FD1C5, 0x5AA9FF, 0xA78BFA, 0xF472B6];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Quant {
    None,
    Sixteenth,
    Eighth,
    Beat,
    Bar,
    Bars2,
    Bars4,
}

impl Quant {
    pub const ALL: [Quant; 7] = [Quant::None, Quant::Sixteenth, Quant::Eighth, Quant::Beat, Quant::Bar, Quant::Bars2, Quant::Bars4];
    /// The grid in beats; `bar` is beats per bar.
    pub fn beats(self, bar: f64) -> f64 {
        match self {
            Quant::None => 0.0,
            Quant::Sixteenth => 0.25,
            Quant::Eighth => 0.5,
            Quant::Beat => 1.0,
            Quant::Bar => bar,
            Quant::Bars2 => bar * 2.0,
            Quant::Bars4 => bar * 4.0,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Quant::None => "NONE",
            Quant::Sixteenth => "1/16",
            Quant::Eighth => "1/8",
            Quant::Beat => "BEAT",
            Quant::Bar => "1 BAR",
            Quant::Bars2 => "2 BARS",
            Quant::Bars4 => "4 BARS",
        }
    }
    pub fn step(self, dir: i32) -> Quant {
        let i = Quant::ALL.iter().position(|q| *q == self).unwrap_or(0) as i32;
        Quant::ALL[(i + dir).rem_euclid(Quant::ALL.len() as i32) as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum TrackKind {
    Audio,
    Midi,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Note {
    /// Beats from the clip start.
    pub start: f64,
    pub len: f64,
    pub key: u8,
    pub vel: u8,
}

/// A clip's sound for audio tracks: mono samples at `rate`.
pub struct AudioData {
    pub samples: Vec<f32>,
    pub rate: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AudioClip {
    #[serde(skip)]
    pub data: Option<Arc<AudioData>>,
    /// Name of the WAV beside the project file (`audio/<id>.wav`).
    pub data_id: u32,
    /// Tempo the sound was recorded at: what makes its length mean beats.
    pub src_bpm: f64,
    /// Trim, in beats of the recording.
    pub start_b: f64,
    pub end_b: f64,
    pub gain: f32,
    pub reverse: bool,
    /// Stretch (by resampling, so pitch follows) to the project tempo.
    pub warp: bool,
}

impl AudioClip {
    pub fn data_beats(&self) -> f64 {
        match &self.data {
            Some(d) => d.samples.len() as f64 / d.rate.max(1) as f64 * self.src_bpm / 60.0,
            None => 0.0,
        }
    }
    pub fn len_beats(&self) -> f64 {
        (self.end_b - self.start_b).max(0.0)
    }
    /// The same sound as a fresh, untrimmed clip.
    pub fn from_take(data: Arc<AudioData>, id: u32, src_bpm: f64) -> Self {
        let mut c = AudioClip { data: Some(data), data_id: id, src_bpm, start_b: 0.0, end_b: 0.0, gain: 1.0, reverse: false, warp: true };
        c.end_b = c.data_beats();
        c
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MidiClip {
    pub notes: Vec<Note>,
    /// Loop length in beats.
    pub len: f64,
    /// Where the loop starts inside the note timeline (beats).
    pub loop_start: f64,
}

impl MidiClip {
    pub fn empty(len: f64) -> Self {
        MidiClip { notes: Vec::new(), len, loop_start: 0.0 }
    }
    pub fn sort(&mut self) {
        self.notes.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal).then(a.key.cmp(&b.key)));
    }
    pub fn note_at(&self, start: f64, key: u8) -> Option<usize> {
        self.notes.iter().position(|n| n.key == key && start >= n.start - 1e-6 && start < n.start + n.len.max(1e-6) - 1e-6)
    }
    /// Adds a note; false when the clip is full.
    pub fn add(&mut self, n: Note) -> bool {
        if self.notes.len() >= MAX_NOTES {
            return false;
        }
        self.notes.push(n);
        self.sort();
        true
    }
    /// Step entry: a note at (start, key) goes away if there is one, else is added.
    pub fn toggle(&mut self, start: f64, key: u8, len: f64, vel: u8) -> bool {
        if let Some(i) = self.notes.iter().position(|n| n.key == key && (n.start - start).abs() < 1e-6) {
            self.notes.remove(i);
            false
        } else {
            self.add(Note { start, len, key, vel })
        }
    }
    pub fn quantize(&mut self, grid: f64, strength: f64) {
        if grid <= 0.0 {
            return;
        }
        for n in &mut self.notes {
            let q = (n.start / grid).round() * grid;
            n.start += (q - n.start) * strength;
            if n.len < grid * 0.5 {
                n.len = grid * 0.5;
            }
        }
        self.sort();
    }
    pub fn transpose(&mut self, semis: i32) {
        for n in &mut self.notes {
            n.key = (n.key as i32 + semis).clamp(0, 127) as u8;
        }
    }
    /// Doubles the loop and repeats the notes into the new half.
    pub fn double(&mut self) -> bool {
        if self.len * 2.0 > MAX_CLIP_BARS as f64 * 8.0 {
            return false;
        }
        let copies: Vec<Note> = self.notes.iter().map(|n| Note { start: n.start + self.len, ..*n }).collect();
        if self.notes.len() + copies.len() > MAX_NOTES {
            return false;
        }
        self.notes.extend(copies);
        self.len *= 2.0;
        self.sort();
        true
    }
    pub fn halve(&mut self) {
        if self.len > 1.0 {
            self.len /= 2.0;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum AutoParam {
    Vol,
    Pan,
    SendA,
    SendB,
    /// One of the four modulation lanes the Studio publishes on the ModBus.
    Mod(u8),
    /// A dial of the clip's instrument (named by `AutoLane::dev`); its values are the dial's 0..1 place on its range.
    Dev,
}

impl AutoParam {
    /// The lanes every clip can have; the instrument's own dials are added to these per clip.
    pub const ALL: [AutoParam; 8] = [AutoParam::Vol, AutoParam::Pan, AutoParam::SendA, AutoParam::SendB, AutoParam::Mod(0), AutoParam::Mod(1), AutoParam::Mod(2), AutoParam::Mod(3)];
    pub fn label(self) -> String {
        match self {
            AutoParam::Vol => "VOLUME".into(),
            AutoParam::Pan => "PAN".into(),
            AutoParam::SendA => "SEND A".into(),
            AutoParam::SendB => "SEND B".into(),
            AutoParam::Mod(i) => format!("MOD {}", i + 1),
            AutoParam::Dev => "DIAL".into(),
        }
    }
    /// Value range (min, max) of the parameter.
    pub fn range(self) -> (f32, f32) {
        match self {
            AutoParam::Vol => (0.0, 1.5),
            AutoParam::Pan => (-1.0, 1.0),
            _ => (0.0, 1.0),
        }
    }
}

/// How the line runs from one breakpoint to the next.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Curve {
    #[default]
    Linear,
    /// Stays at the first point's value until the next point (a step).
    Hold,
    /// An S-curve (smoothstep): eases out of one point and into the next.
    Smooth,
}

impl Curve {
    pub fn label(self) -> &'static str {
        match self {
            Curve::Linear => "LINEAR",
            Curve::Hold => "HOLD",
            Curve::Smooth => "SMOOTH",
        }
    }
    pub fn next(self) -> Curve {
        match self {
            Curve::Linear => Curve::Hold,
            Curve::Hold => Curve::Smooth,
            Curve::Smooth => Curve::Linear,
        }
    }
}

/// Most breakpoints on one lane, and most lanes on one clip.
pub const MAX_LANE_POINTS: usize = 1024;
pub const MAX_LANES: usize = 32;
/// Two breakpoints are never closer than this (beats).
pub const MIN_GAP: f64 = 1.0 / 64.0;

/// Which lane: one of the built-in parameters, or a dial of the clip's instrument by its label.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LaneId {
    pub param: AutoParam,
    pub dev: String,
}

impl LaneId {
    pub fn builtin(p: AutoParam) -> LaneId {
        LaneId { param: p, dev: String::new() }
    }
    pub fn device(label: &str) -> LaneId {
        LaneId { param: AutoParam::Dev, dev: label.chars().take(48).collect() }
    }
    pub fn label(&self) -> String {
        if self.param == AutoParam::Dev {
            self.dev.clone()
        } else {
            self.param.label()
        }
    }
    pub fn range(&self) -> (f32, f32) {
        self.param.range()
    }
}

/// The line through breakpoints `pts` (sorted by beat) with the shape of each segment in `curves`
/// (`curves[i]` is the segment from point i to i+1; missing = linear), held before the first and after the last.
/// Pure arithmetic, no allocation: the audio thread calls it.
pub fn lane_eval(pts: &[(f64, f32)], curves: &[Curve], beat: f64) -> Option<f32> {
    let first = pts.first()?;
    if beat <= first.0 {
        return Some(first.1);
    }
    let last = pts.last()?;
    if beat >= last.0 {
        return Some(last.1);
    }
    let i = pts.partition_point(|q| q.0 <= beat);
    let (a, b) = (pts[i - 1], pts[i]);
    let t = ((beat - a.0) / (b.0 - a.0).max(1e-9)) as f32;
    Some(match curves.get(i - 1).copied().unwrap_or_default() {
        Curve::Linear => a.1 + (b.1 - a.1) * t,
        Curve::Hold => a.1,
        Curve::Smooth => a.1 + (b.1 - a.1) * (t * t * (3.0 - 2.0 * t)),
    })
}

/// Shapes a lane can be filled with in one tap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preset {
    RampUp,
    RampDown,
    Triangle,
    Sine,
    Square,
    RandomSteps,
}

impl Preset {
    pub const ALL: [Preset; 6] = [Preset::RampUp, Preset::RampDown, Preset::Triangle, Preset::Sine, Preset::Square, Preset::RandomSteps];
    pub fn label(self) -> &'static str {
        match self {
            Preset::RampUp => "RAMP UP",
            Preset::RampDown => "RAMP DOWN",
            Preset::Triangle => "TRIANGLE",
            Preset::Sine => "SINE",
            Preset::Square => "SQUARE",
            Preset::RandomSteps => "RANDOM STEPS",
        }
    }
    pub fn step(self, d: i32) -> Preset {
        let i = Preset::ALL.iter().position(|p| *p == self).unwrap_or(0) as i32;
        Preset::ALL[(i + d).rem_euclid(Preset::ALL.len() as i32) as usize]
    }
    /// The breakpoints of this shape over `len` beats, `cycles` times, between `lo` and `hi`.
    /// `seed` only matters for the random steps (the same seed gives the same steps).
    pub fn generate(self, len: f64, cycles: u32, lo: f32, hi: f32, seed: u64) -> (Vec<(f64, f32)>, Vec<Curve>) {
        let cycles = cycles.clamp(1, 16);
        let len = len.max(MIN_GAP * 4.0);
        let p = len / cycles as f64;
        let mid = (lo + hi) * 0.5;
        let amp = (hi - lo) * 0.5;
        let mut pts: Vec<(f64, f32)> = Vec::new();
        let mut cv: Vec<Curve> = Vec::new();
        match self {
            Preset::RampUp | Preset::RampDown => {
                let (a, b) = if self == Preset::RampUp { (lo, hi) } else { (hi, lo) };
                for c in 0..cycles {
                    let s = c as f64 * p;
                    pts.push((s, a));
                    cv.push(Curve::Linear);
                    // The drop back to the start happens within one gap, so the next cycle begins cleanly.
                    pts.push((if c + 1 == cycles { len } else { s + p - MIN_GAP }, b));
                    cv.push(Curve::Linear);
                }
            }
            Preset::Triangle => {
                for c in 0..cycles {
                    let s = c as f64 * p;
                    pts.push((s, lo));
                    cv.push(Curve::Linear);
                    pts.push((s + p * 0.5, hi));
                    cv.push(Curve::Linear);
                }
                pts.push((len, lo));
                cv.push(Curve::Linear);
            }
            Preset::Sine => {
                let n = 16;
                for c in 0..cycles {
                    for k in 0..n {
                        let x = k as f64 / n as f64;
                        pts.push((c as f64 * p + x * p, mid - amp * (x * std::f64::consts::TAU).cos() as f32));
                        cv.push(Curve::Linear);
                    }
                }
                pts.push((len, lo));
                cv.push(Curve::Linear);
            }
            Preset::Square => {
                for c in 0..cycles {
                    let s = c as f64 * p;
                    pts.push((s, hi));
                    cv.push(Curve::Hold);
                    pts.push((s + p * 0.5, lo));
                    cv.push(Curve::Hold);
                }
            }
            Preset::RandomSteps => {
                let n = (cycles as usize * 4).min(64);
                let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
                for k in 0..n {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    let r = (x >> 11) as f64 / (1u64 << 53) as f64;
                    pts.push((len * k as f64 / n as f64, lo + (hi - lo) * r as f32));
                    cv.push(Curve::Hold);
                }
            }
        }
        for q in pts.iter_mut() {
            q.1 = q.1.clamp(lo.min(hi), lo.max(hi));
        }
        (pts, cv)
    }
}

/// Raw control moves turned into a few breakpoints: the values are smoothed (a short moving average), then
/// thinned with the Ramer-Douglas-Peucker rule so the line stays within `tol` (a fraction of `range`) of the
/// smoothed move. `samples` are (beat, value) in time order. At most `max` points come back.
pub fn thin_samples(samples: &[(f64, f32)], range: (f32, f32), tol: f32, max: usize) -> Vec<(f64, f32)> {
    let mut s: Vec<(f64, f32)> = Vec::with_capacity(samples.len());
    for q in samples.iter().filter(|q| q.0.is_finite() && q.1.is_finite()) {
        match s.last_mut() {
            Some(l) if q.0 <= l.0 + 1e-9 => l.1 = q.1,
            _ => s.push(*q),
        }
    }
    if s.len() < 3 {
        return s;
    }
    // Smooth: a 5-point moving average that keeps the two ends where they were.
    let raw: Vec<f32> = s.iter().map(|q| q.1).collect();
    for i in 1..s.len() - 1 {
        let (a, b) = (i.saturating_sub(2), (i + 2).min(s.len() - 1));
        let w = &raw[a..=b];
        s[i].1 = w.iter().sum::<f32>() / w.len() as f32;
    }
    let tol = tol.max(1e-6) * (range.1 - range.0).abs();
    let mut keep = vec![false; s.len()];
    keep[0] = true;
    keep[s.len() - 1] = true;
    let mut stack = vec![(0usize, s.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (pa, pb) = (s[a], s[b]);
        let mut worst = (0.0f32, a);
        for i in a + 1..b {
            let t = ((s[i].0 - pa.0) / (pb.0 - pa.0).max(1e-9)) as f32;
            let d = (s[i].1 - (pa.1 + (pb.1 - pa.1) * t)).abs();
            if d > worst.0 {
                worst = (d, i);
            }
        }
        if worst.0 > tol && worst.1 > a {
            keep[worst.1] = true;
            stack.push((a, worst.1));
            stack.push((worst.1, b));
        }
    }
    let mut out: Vec<(f64, f32)> = s.iter().zip(&keep).filter(|(_, k)| **k).map(|(q, _)| *q).collect();
    // Still too many: keep the evenly spaced ones (the ends stay).
    while out.len() > max.max(2) {
        let step = out.len().div_ceil(max.max(2));
        let last = *out.last().unwrap();
        out = out.iter().step_by(step).copied().collect();
        if out.last().map(|q| q.0) != Some(last.0) {
            out.push(last);
        }
        if step == 1 {
            break;
        }
    }
    out
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AutoLane {
    pub param: AutoParam,
    /// For `AutoParam::Dev`: the label of the instrument's dial.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dev: String,
    /// (beat in the clip, value), sorted by beat.
    pub points: Vec<(f64, f32)>,
    /// The shape of the segment after each point (missing in a file from before shapes existed = linear).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<Curve>,
}

impl AutoLane {
    pub fn new(id: &LaneId) -> AutoLane {
        AutoLane { param: id.param, dev: id.dev.clone(), points: Vec::new(), curves: Vec::new() }
    }
    pub fn id(&self) -> LaneId {
        LaneId { param: self.param, dev: self.dev.clone() }
    }
    pub fn range(&self) -> (f32, f32) {
        self.param.range()
    }
    /// The value at `beat` (the segment shapes, held outside the first and last point).
    pub fn value_at(&self, beat: f64) -> Option<f32> {
        lane_eval(&self.points, &self.curves, beat)
    }
    pub fn curve_at(&self, i: usize) -> Curve {
        self.curves.get(i).copied().unwrap_or_default()
    }
    /// Keeps `curves` as long as `points`.
    fn fit(&mut self) {
        self.curves.resize(self.points.len(), Curve::Linear);
    }
    /// Removes the points from `a` to `b` beats (inclusive); returns how many went.
    pub fn cut(&mut self, a: f64, b: f64) -> usize {
        let (a, b) = (a.min(b), a.max(b));
        self.fit();
        let before = self.points.len();
        let mut i = 0;
        self.curves.retain(|_| {
            let q = self.points[i].0;
            i += 1;
            q < a - 1e-9 || q > b + 1e-9
        });
        self.points.retain(|q| q.0 < a - 1e-9 || q.0 > b + 1e-9);
        before - self.points.len()
    }
    /// Records a point (replacing one within a 1/32 beat).
    pub fn record(&mut self, beat: f64, value: f32) {
        self.fit();
        if let Some(q) = self.points.iter_mut().find(|q| (q.0 - beat).abs() < 1.0 / 32.0) {
            q.1 = value;
            return;
        }
        if self.points.len() >= MAX_LANE_POINTS {
            return;
        }
        let i = self.points.partition_point(|q| q.0 < beat);
        self.points.insert(i, (beat, value));
        self.curves.insert(i, Curve::Linear);
    }
    /// A breakpoint at (`beat`, `value`), clamped into the clip and the parameter's range. One already within a
    /// gap of that beat only changes its value. Returns its index, or None when the lane is full.
    pub fn insert(&mut self, beat: f64, value: f32, len: f64) -> Option<usize> {
        self.fit();
        let (lo, hi) = self.range();
        let beat = beat.clamp(0.0, len.max(0.0));
        let value = value.clamp(lo, hi);
        if let Some(i) = self.points.iter().position(|q| (q.0 - beat).abs() < MIN_GAP) {
            self.points[i].1 = value;
            return Some(i);
        }
        if self.points.len() >= MAX_LANE_POINTS {
            return None;
        }
        let i = self.points.partition_point(|q| q.0 < beat);
        // A new point carries on the shape of the segment it lands in.
        let shape = if i > 0 { self.curves[i - 1] } else { Curve::Linear };
        self.points.insert(i, (beat, value));
        self.curves.insert(i, shape);
        Some(i)
    }
    /// Takes point `i` away.
    pub fn remove(&mut self, i: usize) -> bool {
        self.fit();
        if i >= self.points.len() {
            return false;
        }
        self.points.remove(i);
        self.curves.remove(i);
        true
    }
    /// Moves point `i` to (`beat`, `value`) without passing its neighbours; returns where it is (always `i`).
    pub fn move_point(&mut self, i: usize, beat: f64, value: f32, len: f64) -> usize {
        self.fit();
        let (lo, hi) = self.range();
        if i >= self.points.len() {
            return i;
        }
        let min = if i > 0 { self.points[i - 1].0 + MIN_GAP } else { 0.0 };
        let max = if i + 1 < self.points.len() { self.points[i + 1].0 - MIN_GAP } else { len.max(min) };
        self.points[i] = (beat.clamp(min, max.max(min)), value.clamp(lo, hi));
        i
    }
    pub fn set_curve(&mut self, i: usize, c: Curve) -> bool {
        self.fit();
        match self.curves.get_mut(i) {
            Some(x) => {
                let ch = *x != c;
                *x = c;
                ch
            }
            None => false,
        }
    }
    /// Replaces everything from `from` to `to` beats with `new` (a recorded pass), keeping the rest.
    pub fn merge(&mut self, new: &[(f64, f32)], from: f64, to: f64) {
        self.fit();
        let (a, b) = (from.min(to) - 1e-9, from.max(to) + 1e-9);
        let mut kept: Vec<(f64, f32, Curve)> = self.points.iter().zip(&self.curves).filter(|(q, _)| q.0 < a || q.0 > b).map(|(q, c)| (q.0, q.1, *c)).collect();
        kept.extend(new.iter().map(|q| (q.0, q.1, Curve::Linear)));
        kept.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
        kept.truncate(MAX_LANE_POINTS);
        self.points = kept.iter().map(|q| (q.0, q.1)).collect();
        self.curves = kept.iter().map(|q| q.2).collect();
    }
    /// Pulls a lane read from a file into shape: finite numbers inside the clip and the parameter's range, in
    /// time order, no two points on one beat, at most `MAX_LANE_POINTS`, one shape per point.
    pub fn sanitize(&mut self, len: f64) {
        if self.param != AutoParam::Dev {
            self.dev.clear();
        } else {
            self.dev = self.dev.chars().take(48).collect();
        }
        let (lo, hi) = self.range();
        self.fit();
        let top = if len.is_finite() && len > 0.0 { len } else { f64::MAX };
        let mut v: Vec<(f64, f32, Curve)> = self.points.iter().zip(&self.curves).filter(|(q, _)| q.0.is_finite() && q.1.is_finite()).map(|(q, c)| (q.0.clamp(0.0, top), q.1.clamp(lo, hi), *c)).collect();
        v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        v.dedup_by(|b, a| (b.0 - a.0).abs() < 1e-9);
        v.truncate(MAX_LANE_POINTS);
        self.points = v.iter().map(|q| (q.0, q.1)).collect();
        self.curves = v.iter().map(|q| q.2).collect();
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Clip {
    pub name: String,
    pub content: ContentSer,
    pub looping: bool,
    /// Launch quantisation of this clip; `None` follows the project.
    pub quant: Option<Quant>,
    #[serde(default)]
    pub auto: Vec<AutoLane>,
    /// The instrument (a note-bus instrument name) this clip plays into instead of its track's; None follows the track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

/// The serialisable shape of `Content` (audio refers to its WAV by id).
#[derive(Clone, Serialize, Deserialize)]
pub enum ContentSer {
    Midi(MidiClip),
    Audio(AudioClip),
}

impl Clip {
    pub fn midi(name: &str, m: MidiClip) -> Clip {
        Clip { name: name.into(), content: ContentSer::Midi(m), looping: true, quant: None, auto: Vec::new(), device: None }
    }
    pub fn audio(name: &str, a: AudioClip) -> Clip {
        Clip { name: name.into(), content: ContentSer::Audio(a), looping: true, quant: None, auto: Vec::new(), device: None }
    }
    pub fn len_beats(&self) -> f64 {
        match &self.content {
            ContentSer::Midi(m) => m.len,
            ContentSer::Audio(a) => a.len_beats(),
        }
    }
    pub fn is_midi(&self) -> bool {
        matches!(self.content, ContentSer::Midi(_))
    }
    pub fn as_midi(&self) -> Option<&MidiClip> {
        match &self.content {
            ContentSer::Midi(m) => Some(m),
            _ => None,
        }
    }
    pub fn as_midi_mut(&mut self) -> Option<&mut MidiClip> {
        match &mut self.content {
            ContentSer::Midi(m) => Some(m),
            _ => None,
        }
    }
    pub fn as_audio(&self) -> Option<&AudioClip> {
        match &self.content {
            ContentSer::Audio(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_audio_mut(&mut self) -> Option<&mut AudioClip> {
        match &mut self.content {
            ContentSer::Audio(a) => Some(a),
            _ => None,
        }
    }
    /// The built-in lane for `p` (not an instrument dial).
    pub fn lane(&self, p: AutoParam) -> Option<&AutoLane> {
        self.auto.iter().find(|l| l.param == p && l.dev.is_empty())
    }
    pub fn lane_mut(&mut self, p: AutoParam) -> &mut AutoLane {
        self.lane_id_mut(&LaneId::builtin(p))
    }
    pub fn lane_id(&self, id: &LaneId) -> Option<&AutoLane> {
        self.auto.iter().find(|l| l.param == id.param && l.dev == id.dev)
    }
    /// The lane `id`, made empty if the clip has none yet.
    pub fn lane_id_mut(&mut self, id: &LaneId) -> &mut AutoLane {
        if let Some(i) = self.auto.iter().position(|l| l.param == id.param && l.dev == id.dev) {
            return &mut self.auto[i];
        }
        self.auto.push(AutoLane::new(id));
        self.auto.last_mut().unwrap()
    }
    /// Drops lanes with no points (after an edit emptied them).
    pub fn prune_lanes(&mut self) {
        self.auto.retain(|l| !l.points.is_empty());
    }
    /// Pulls the clip's lanes and device name into shape (see `AutoLane::sanitize`).
    pub fn sanitize(&mut self) {
        let len = self.len_beats();
        self.device = self.device.take().map(|d| d.chars().take(64).collect::<String>()).filter(|d| !d.trim().is_empty());
        for l in &mut self.auto {
            l.sanitize(len);
        }
        let mut seen: Vec<LaneId> = Vec::new();
        self.auto.retain(|l| {
            let id = l.id();
            let fresh = !l.points.is_empty() && (l.param != AutoParam::Dev || !l.dev.is_empty()) && !seen.contains(&id);
            if fresh {
                seen.push(id);
            }
            fresh
        });
        self.auto.truncate(MAX_LANES);
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ArrClip {
    /// Where it sits on the timeline, in beats.
    pub start: f64,
    pub len: f64,
    /// How far into the clip's loop it begins (beats).
    pub offset: f64,
    pub clip: Clip,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Track {
    pub name: String,
    pub kind: TrackKind,
    pub color: u8,
    pub vol: f32,
    pub pan: f32,
    pub send_a: f32,
    pub send_b: f32,
    pub mute: bool,
    pub solo: bool,
    pub arm: bool,
    /// Audio tracks: pass the input through the strip while armed.
    pub monitor: bool,
    /// Audio tracks: the AudioBus source recorded (an app's output name).
    pub input: Option<String>,
    /// MIDI tracks: the note source recorded (its NoteBus name).
    pub rec_from: Option<String>,
    /// MIDI tracks: the instrument played (its NoteBus name); None = nothing.
    pub instrument: Option<String>,
    pub slots: Vec<Option<Clip>>,
    pub arr: Vec<ArrClip>,
    /// The insert chain (at most `insert::SLOTS`), before the strip. Projects written before it have none.
    #[serde(default)]
    pub fx: Vec<super::insert::Insert>,
    /// Note tracks: the app this track is heard through (its AudioBus name), read for FOLLOW, ENV and keys.
    #[serde(default)]
    pub tap: Option<String>,
}

impl Track {
    pub fn new(i: usize, kind: TrackKind) -> Track {
        Track {
            name: format!("{} {}", if kind == TrackKind::Midi { "MIDI" } else { "AUDIO" }, i + 1),
            kind,
            color: (i % 8) as u8,
            vol: 0.85,
            pan: 0.0,
            send_a: 0.0,
            send_b: 0.0,
            mute: false,
            solo: false,
            arm: false,
            monitor: false,
            input: None,
            rec_from: None,
            instrument: None,
            slots: (0..SCENES).map(|_| None).collect(),
            arr: Vec::new(),
            fx: Vec::new(),
            tap: None,
        }
    }
    pub fn has_clips(&self) -> bool {
        self.slots.iter().any(|s| s.is_some()) || !self.arr.is_empty()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub format: u32,
    pub name: String,
    pub bpm: f64,
    pub beats_per_bar: u8,
    /// The note value one signature beat counts: 4 (x/4) or 8 (x/8). The clock and
    /// every position here stay in quarter-note beats, so x/8 is a shorter bar.
    #[serde(default = "four")]
    pub beat_unit: u8,
    pub quant: Quant,
    /// Bars an empty slot records for; 0 = until stopped (rounded up to a bar).
    pub rec_bars: u32,
    pub metronome: bool,
    pub count_in: bool,
    pub master: f32,
    pub reverb_size: f32,
    pub reverb_level: f32,
    /// Delay time in beats and its feedback.
    pub delay_beats: f64,
    pub delay_fb: f32,
    pub delay_level: f32,
    pub loop_on: bool,
    pub loop_a: f64,
    pub loop_b: f64,
    pub scenes: Vec<Scene>,
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub next_audio_id: u32,
    /// Swing in percent (50 = straight, 75 = hard): how late the off-beat 16th of a note clip lands.
    #[serde(default = "fifty")]
    pub swing: u8,
    /// Punch: an overdub only keeps what lands between `punch_in` and `punch_out` (beats from the clip start).
    #[serde(default)]
    pub punch_on: bool,
    #[serde(default)]
    pub punch_in: f64,
    #[serde(default = "four_beats")]
    pub punch_out: f64,
    /// The built-in modulators and the routes from them (and from outside sources) to parameters.
    #[serde(default)]
    pub modm: super::modsrc::ModSetup,
}

fn four_beats() -> f64 {
    4.0
}

fn fifty() -> u8 {
    50
}

impl Default for Project {
    fn default() -> Self {
        Project {
            format: FORMAT,
            name: "Untitled".into(),
            bpm: 120.0,
            beats_per_bar: 4,
            beat_unit: 4,
            quant: Quant::Bar,
            rec_bars: 2,
            metronome: false,
            count_in: false,
            master: 0.9,
            reverb_size: 0.6,
            reverb_level: 1.0,
            delay_beats: 0.75,
            delay_fb: 0.4,
            delay_level: 1.0,
            loop_on: false,
            loop_a: 0.0,
            loop_b: 16.0,
            scenes: (0..SCENES).map(|i| Scene { name: format!("{}", i + 1) }).collect(),
            tracks: (0..TRACKS).map(|i| Track::new(i, if i < 4 { TrackKind::Midi } else { TrackKind::Audio })).collect(),
            next_audio_id: 1,
            swing: 50,
            punch_on: false,
            punch_in: 0.0,
            punch_out: 4.0,
            modm: Default::default(),
        }
    }
}

impl Project {
    /// The swing as beats of delay on an off-beat 16th (0 straight, 0.125 at 75 percent).
    /// The punch window while punch is on.
    pub fn punch_window(&self) -> Option<(f64, f64)> {
        (self.punch_on && self.punch_out > self.punch_in).then_some((self.punch_in, self.punch_out))
    }
    pub fn swing_beats(&self) -> f64 {
        (self.swing.clamp(50, 75) as f64 - 50.0) * 0.005
    }
    pub fn bar(&self) -> f64 {
        self.beats_per_bar.max(1) as f64 * 4.0 / self.beat_unit.max(1) as f64
    }
    /// What the shared clock's whole-number beats per bar should read (6/8 is 3 beats).
    pub fn clock_beats(&self) -> u8 {
        (self.bar().round() as u8).max(1)
    }
    /// "4/4", "6/8".
    pub fn sig_label(&self) -> String {
        format!("{}/{}", self.beats_per_bar, self.beat_unit)
    }
    pub fn clip(&self, t: usize, s: usize) -> Option<&Clip> {
        self.tracks.get(t)?.slots.get(s)?.as_ref()
    }
    pub fn clip_mut(&mut self, t: usize, s: usize) -> Option<&mut Clip> {
        self.tracks.get_mut(t)?.slots.get_mut(s)?.as_mut()
    }
    pub fn put(&mut self, t: usize, s: usize, clip: Option<Clip>) {
        if let Some(slot) = self.tracks.get_mut(t).and_then(|tr| tr.slots.get_mut(s)) {
            *slot = clip;
        }
    }
    /// A new empty MIDI clip of `bars` bars in an empty slot (kept if one exists).
    pub fn new_midi_clip(&mut self, t: usize, s: usize, bars: u32) -> bool {
        let len = self.bar() * bars.clamp(1, MAX_CLIP_BARS) as f64;
        match self.tracks.get(t) {
            Some(tr) if tr.kind == TrackKind::Midi && tr.slots.get(s).is_some_and(|c| c.is_none()) => {
                self.put(t, s, Some(Clip::midi(&format!("Clip {}", s + 1), MidiClip::empty(len))));
                true
            }
            _ => false,
        }
    }
    /// Copies slot (t, s) into the next free slot of the same track.
    pub fn duplicate(&mut self, t: usize, s: usize) -> Option<usize> {
        let clip = self.clip(t, s)?.clone();
        let free = (s + 1..SCENES).chain(0..s).find(|i| self.tracks[t].slots[*i].is_none())?;
        self.tracks[t].slots[free] = Some(clip);
        Some(free)
    }
    /// A track's kind can change only while it holds nothing.
    pub fn set_kind(&mut self, t: usize, kind: TrackKind) -> bool {
        let Some(tr) = self.tracks.get_mut(t) else { return false };
        if tr.kind == kind {
            return true;
        }
        if tr.has_clips() {
            return false;
        }
        tr.kind = kind;
        tr.name = format!("{} {}", if kind == TrackKind::Midi { "MIDI" } else { "AUDIO" }, t + 1);
        true
    }
    pub fn any_solo(&self) -> bool {
        self.tracks.iter().any(|t| t.solo)
    }
    /// Whether track `t` is heard (not muted, and not shut out by a solo).
    pub fn audible(&self, t: usize) -> bool {
        let tr = &self.tracks[t];
        !tr.mute && (!self.any_solo() || tr.solo)
    }
    pub fn song_beats(&self) -> f64 {
        self.tracks.iter().flat_map(|t| t.arr.iter()).map(|c| c.start + c.len).fold(0.0, f64::max)
    }

    // ---- arrangement ----
    /// Puts a clip on a lane (false when the lane is full or has no room).
    pub fn arr_add(&mut self, t: usize, start: f64, len: f64, offset: f64, clip: Clip) -> bool {
        let Some(tr) = self.tracks.get_mut(t) else { return false };
        if tr.arr.len() >= MAX_ARR || len <= 0.0 {
            return false;
        }
        // Whatever it lands on is cut back, as when recording over a take.
        let end = start + len;
        let mut keep: Vec<ArrClip> = Vec::new();
        for c in tr.arr.drain(..) {
            let (cs, ce) = (c.start, c.start + c.len);
            if ce <= start + 1e-9 || cs >= end - 1e-9 {
                keep.push(c);
                continue;
            }
            if cs < start - 1e-9 {
                keep.push(ArrClip { len: start - cs, ..c.clone() });
            }
            if ce > end + 1e-9 {
                keep.push(ArrClip { start: end, len: ce - end, offset: c.offset + (end - cs), ..c.clone() });
            }
        }
        keep.push(ArrClip { start, len, offset, clip });
        keep.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
        tr.arr = keep;
        true
    }
    pub fn arr_at(&self, t: usize, beat: f64) -> Option<usize> {
        self.tracks.get(t)?.arr.iter().position(|c| beat >= c.start - 1e-9 && beat < c.start + c.len - 1e-9)
    }
    pub fn arr_delete(&mut self, t: usize, i: usize) -> bool {
        match self.tracks.get_mut(t) {
            Some(tr) if i < tr.arr.len() => {
                tr.arr.remove(i);
                true
            }
            _ => false,
        }
    }
    /// Splits clip `i` at `beat` into two that play as before.
    pub fn arr_split(&mut self, t: usize, i: usize, beat: f64) -> bool {
        let Some(tr) = self.tracks.get_mut(t) else { return false };
        let Some(c) = tr.arr.get(i).cloned() else { return false };
        if beat <= c.start + 1e-6 || beat >= c.start + c.len - 1e-6 || tr.arr.len() >= MAX_ARR {
            return false;
        }
        let cut = beat - c.start;
        tr.arr[i].len = cut;
        tr.arr.insert(i + 1, ArrClip { start: beat, len: c.len - cut, offset: c.offset + cut, clip: c.clip });
        true
    }
    /// Moves clip `i` so it starts at `start` (landing cuts what is under it).
    pub fn arr_move(&mut self, t: usize, i: usize, start: f64) -> Option<usize> {
        let tr = self.tracks.get_mut(t)?;
        if i >= tr.arr.len() {
            return None;
        }
        let c = tr.arr.remove(i);
        let start = start.max(0.0);
        if self.arr_add(t, start, c.len, c.offset, c.clip.clone()) {
            self.arr_at(t, start + 1e-6)
        } else {
            // No room: put it back where it was.
            self.tracks[t].arr.push(c);
            self.tracks[t].arr.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
            None
        }
    }
    /// A copy right after clip `i`.
    pub fn arr_duplicate(&mut self, t: usize, i: usize) -> bool {
        let Some(c) = self.tracks.get(t).and_then(|tr| tr.arr.get(i)).cloned() else { return false };
        self.arr_add(t, c.start + c.len, c.len, c.offset + c.len, c.clip)
    }

    // ---- serialisation ----
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    pub fn from_json(s: &str) -> Result<Project, String> {
        let mut p: Project = serde_json::from_str(s).map_err(|e| e.to_string())?;
        if p.format > FORMAT {
            return Err(format!("project format {} is newer than this Studio ({FORMAT})", p.format));
        }
        // Keep the invariants the rest of the code leans on.
        p.tracks.truncate(TRACKS);
        while p.tracks.len() < TRACKS {
            let i = p.tracks.len();
            p.tracks.push(Track::new(i, TrackKind::Audio));
        }
        for t in &mut p.tracks {
            t.slots.truncate(SCENES);
            while t.slots.len() < SCENES {
                t.slots.push(None);
            }
        }
        p.scenes.truncate(SCENES);
        while p.scenes.len() < SCENES {
            let i = p.scenes.len();
            p.scenes.push(Scene { name: format!("{}", i + 1) });
        }
        p.bpm = p.bpm.clamp(30.0, 300.0);
        p.beats_per_bar = p.beats_per_bar.clamp(1, 12);
        p.beat_unit = if p.beat_unit == 8 { 8 } else { 4 };
        p.sanitize();
        for t in &mut p.tracks {
            t.fx.truncate(super::insert::SLOTS);
            for f in &mut t.fx {
                f.sanitize();
            }
        }
        p.modm.sanitize();
        Ok(p)
    }
    /// Pulls every loaded setting into the range its control can reach, so a hand-edited or damaged file
    /// cannot ask for a multi-gigabyte take buffer, a delay longer than the engine's, or a loop that ends
    /// before it starts.
    fn sanitize(&mut self) {
        let unit = |v: f32, hi: f32, dflt: f32| if v.is_finite() { v.clamp(0.0, hi) } else { dflt };
        // The signature stepper's own range: 2-7 over 4, 2-12 over 8.
        self.beats_per_bar = self.beats_per_bar.clamp(2, if self.beat_unit == 8 { 12 } else { 7 });
        if ![0, 1, 2, 4, 8].contains(&self.rec_bars) {
            self.rec_bars = 2;
        }
        self.master = unit(self.master, 1.5, 0.9);
        self.reverb_size = unit(self.reverb_size, 1.0, 0.6);
        self.reverb_level = unit(self.reverb_level, 1.0, 1.0);
        self.delay_fb = unit(self.delay_fb, 0.95, 0.4);
        self.delay_level = unit(self.delay_level, 1.0, 1.0);
        self.delay_beats = if self.delay_beats.is_finite() { self.delay_beats.clamp(0.25, 4.0) } else { 0.75 };
        if !(self.loop_a.is_finite() && self.loop_b.is_finite()) || self.loop_a < 0.0 {
            self.loop_a = 0.0;
            self.loop_b = 16.0;
        }
        if self.loop_b < self.loop_a + self.bar() {
            self.loop_b = self.loop_a + self.bar();
        }
        for t in &mut self.tracks {
            for c in t.slots.iter_mut().flatten() {
                c.sanitize();
            }
            for a in t.arr.iter_mut() {
                a.clip.sanitize();
            }
            t.vol = unit(t.vol, 1.5, 0.85);
            t.send_a = unit(t.send_a, 1.0, 0.0);
            t.send_b = unit(t.send_b, 1.0, 0.0);
            t.pan = if t.pan.is_finite() { t.pan.clamp(-1.0, 1.0) } else { 0.0 };
            t.name = t.name.chars().take(12).collect();
        }
    }
    /// Every audio clip's data id, slots and arrangement.
    pub fn audio_ids(&self) -> Vec<u32> {
        let mut ids = Vec::new();
        for t in &self.tracks {
            for c in t.slots.iter().flatten().chain(t.arr.iter().map(|a| &a.clip)) {
                if let Some(a) = c.as_audio() {
                    if !ids.contains(&a.data_id) {
                        ids.push(a.data_id);
                    }
                }
            }
        }
        ids
    }
    /// Mutable access to every audio clip (to re-attach loaded sound).
    pub fn for_each_audio(&mut self, mut f: impl FnMut(&mut AudioClip)) {
        for t in &mut self.tracks {
            for c in t.slots.iter_mut().flatten() {
                if let Some(a) = c.as_audio_mut() {
                    f(a);
                }
            }
            for ac in &mut t.arr {
                if let Some(a) = ac.clip.as_audio_mut() {
                    f(a);
                }
            }
        }
    }
}

/// Undo / redo by snapshot. Clips share their sound by `Arc`, so a snapshot
/// is a few kilobytes of notes, not a copy of the audio.
pub struct History {
    undo: Vec<Project>,
    redo: Vec<Project>,
}

const HISTORY: usize = 64;

impl History {
    pub fn new() -> Self {
        History { undo: Vec::new(), redo: Vec::new() }
    }
    /// Call with the state BEFORE an edit.
    pub fn record(&mut self, before: &Project) {
        self.undo.push(before.clone());
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    /// Forgets the snapshot `record` just took (the edit changed nothing).
    pub fn cancel(&mut self) {
        self.undo.pop();
    }
    pub fn undo(&mut self, now: &Project) -> Option<Project> {
        let prev = self.undo.pop()?;
        self.redo.push(now.clone());
        Some(prev)
    }
    pub fn redo(&mut self, now: &Project) -> Option<Project> {
        let next = self.redo.pop()?;
        self.undo.push(now.clone());
        Some(next)
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn midi(len: f64) -> Clip {
        Clip::midi("c", MidiClip::empty(len))
    }

    #[test]
    fn a_new_project_has_eight_tracks_sixteen_scenes_and_empty_slots() {
        let p = Project::default();
        assert_eq!(p.tracks.len(), TRACKS);
        assert!(p.tracks.iter().all(|t| t.slots.len() == SCENES && t.slots.iter().all(|s| s.is_none())));
        assert_eq!(p.scenes.len(), SCENES);
        assert_eq!(p.tracks[0].kind, TrackKind::Midi);
        assert_eq!(p.tracks[7].kind, TrackKind::Audio);
    }

    #[test]
    fn quantize_grids_are_in_beats() {
        assert_eq!(Quant::Bar.beats(3.0), 3.0);
        assert_eq!(Quant::Bars2.beats(4.0), 8.0);
        assert_eq!(Quant::None.beats(4.0), 0.0);
        assert_eq!(Quant::Bars4.step(1), Quant::None, "wraps");
    }

    #[test]
    fn midi_edits_quantize_transpose_double_and_toggle() {
        let mut m = MidiClip::empty(4.0);
        m.add(Note { start: 0.13, len: 0.1, key: 60, vel: 100 });
        m.add(Note { start: 1.9, len: 0.5, key: 64, vel: 90 });
        m.quantize(0.25, 1.0);
        assert!((m.notes[0].start - 0.25).abs() < 1e-9);
        assert!((m.notes[1].start - 2.0).abs() < 1e-9);
        assert!(m.notes[0].len >= 0.125);
        m.transpose(12);
        assert_eq!(m.notes[0].key, 72);
        m.transpose(200);
        assert_eq!(m.notes[0].key, 127, "clamped to the MIDI range");
        assert!(m.double());
        assert_eq!(m.len, 8.0);
        assert_eq!(m.notes.len(), 4);
        assert!(m.notes.windows(2).all(|w| w[0].start <= w[1].start), "kept sorted");
        assert!(!m.toggle(0.25, 127, 0.25, 100), "toggling an existing note removes it");
        assert!(m.toggle(0.25, 127, 0.25, 100), "and again adds it");
    }

    #[test]
    fn a_full_clip_refuses_more_notes() {
        let mut m = MidiClip::empty(64.0);
        for i in 0..MAX_NOTES {
            assert!(m.add(Note { start: i as f64 * 0.1, len: 0.1, key: 60, vel: 90 }));
        }
        assert!(!m.add(Note { start: 63.0, len: 0.1, key: 61, vel: 90 }));
        assert!(!m.double());
    }

    #[test]
    fn a_track_changes_kind_only_while_empty() {
        let mut p = Project::default();
        assert!(p.set_kind(0, TrackKind::Audio));
        assert!(p.set_kind(1, TrackKind::Midi), "same kind is fine");
        assert!(p.new_midi_clip(1, 0, 2));
        assert!(!p.set_kind(1, TrackKind::Audio), "a track with a clip keeps its kind");
        assert!(!p.new_midi_clip(0, 0, 2), "audio tracks take no MIDI clips");
        assert!(!p.new_midi_clip(1, 0, 2), "an occupied slot is kept");
        assert_eq!(p.clip(1, 0).unwrap().len_beats(), 8.0);
    }

    #[test]
    fn duplicate_goes_to_the_next_free_slot_and_wraps() {
        let mut p = Project::default();
        p.new_midi_clip(0, 3, 1);
        assert_eq!(p.duplicate(0, 3), Some(4));
        for s in 0..SCENES {
            if p.tracks[0].slots[s].is_none() {
                p.new_midi_clip(0, s, 1);
            }
        }
        assert_eq!(p.duplicate(0, 3), None, "a full track has no room");
    }

    #[test]
    fn solo_shuts_out_the_others_and_mute_wins() {
        let mut p = Project::default();
        assert!(p.audible(0) && p.audible(1));
        p.tracks[1].solo = true;
        assert!(!p.audible(0) && p.audible(1));
        p.tracks[1].mute = true;
        assert!(!p.audible(1), "mute beats solo");
    }

    #[test]
    fn arrangement_clips_cut_what_they_land_on_split_and_move() {
        let mut p = Project::default();
        assert!(p.arr_add(0, 0.0, 16.0, 0.0, midi(4.0)));
        assert!(p.arr_add(0, 4.0, 4.0, 0.0, midi(4.0)));
        let lane = &p.tracks[0].arr;
        assert_eq!(lane.len(), 3, "the long clip is cut around the new one: {:?}", lane.iter().map(|c| (c.start, c.len)).collect::<Vec<_>>());
        assert_eq!((lane[0].start, lane[0].len), (0.0, 4.0));
        assert_eq!((lane[2].start, lane[2].len, lane[2].offset), (8.0, 8.0, 8.0), "its tail keeps the loop phase");
        assert!(p.arr_split(0, 0, 2.0));
        assert_eq!(p.tracks[0].arr[1].offset, 2.0);
        assert!(!p.arr_split(0, 0, 0.0), "no zero-length halves");
        let i = p.arr_move(0, 0, 16.0).unwrap();
        assert_eq!(p.tracks[0].arr[i].start, 16.0);
        assert!(p.arr_duplicate(0, i));
        assert_eq!(p.arr_at(0, 17.0), Some(i));
        assert!(p.arr_delete(0, i));
        assert_eq!(p.song_beats(), 20.0);
    }

    #[test]
    fn json_round_trips_and_repairs_a_short_file() {
        let mut p = Project::default();
        p.name = "Song".into();
        p.bpm = 93.5;
        p.new_midi_clip(0, 2, 2);
        p.clip_mut(0, 2).unwrap().as_midi_mut().unwrap().add(Note { start: 1.0, len: 0.5, key: 61, vel: 88 });
        p.clip_mut(0, 2).unwrap().lane_mut(AutoParam::Vol).record(0.0, 0.5);
        p.arr_add(0, 0.0, 8.0, 0.0, p.clip(0, 2).unwrap().clone());
        let back = Project::from_json(&p.to_json()).unwrap();
        assert_eq!(back.name, "Song");
        assert_eq!(back.bpm, 93.5);
        assert_eq!(back.clip(0, 2).unwrap().as_midi().unwrap().notes[0].key, 61);
        assert_eq!(back.tracks[0].arr.len(), 1);
        assert_eq!(back.clip(0, 2).unwrap().lane(AutoParam::Vol).unwrap().points.len(), 1);
        // A file with fewer tracks than the Studio has is filled out, not rejected.
        let mut v: serde_json::Value = serde_json::from_str(&p.to_json()).unwrap();
        v["tracks"].as_array_mut().unwrap().truncate(2);
        v["bpm"] = serde_json::json!(9999.0);
        let fixed = Project::from_json(&v.to_string()).unwrap();
        assert_eq!(fixed.tracks.len(), TRACKS);
        assert_eq!(fixed.bpm, 300.0);
        assert!(Project::from_json("not json").is_err());
        let mut newer: serde_json::Value = serde_json::from_str(&p.to_json()).unwrap();
        newer["format"] = serde_json::json!(99);
        assert!(Project::from_json(&newer.to_string()).err().unwrap().contains("newer"));
    }

    #[test]
    fn automation_lanes_interpolate_and_hold() {
        let mut l = AutoLane::new(&LaneId::builtin(AutoParam::Vol));
        assert_eq!(l.value_at(1.0), None);
        l.record(0.0, 0.0);
        l.record(4.0, 1.0);
        assert_eq!(l.value_at(2.0), Some(0.5));
        assert_eq!(l.value_at(-1.0), Some(0.0));
        assert_eq!(l.value_at(9.0), Some(1.0));
        l.record(4.01, 0.2);
        assert_eq!(l.points.len(), 2, "a point within 1/32 beat is replaced");
        l.record(2.0, 0.9);
        assert!(l.points.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn segments_run_linear_hold_or_smooth_and_the_edits_keep_the_shapes_in_step() {
        let mut l = AutoLane::new(&LaneId::builtin(AutoParam::Vol));
        let a = l.insert(0.0, 0.0, 8.0).unwrap();
        let b = l.insert(4.0, 1.0, 8.0).unwrap();
        l.insert(8.0, 0.0, 8.0).unwrap();
        assert_eq!((a, b), (0, 1));
        assert_eq!(l.value_at(2.0), Some(0.5), "linear");
        l.set_curve(0, Curve::Hold);
        assert_eq!(l.value_at(2.0), Some(0.0), "hold stays at the first value");
        assert_eq!(l.value_at(4.0), Some(1.0), "and steps at the next point");
        l.set_curve(0, Curve::Smooth);
        let s = l.value_at(1.0).unwrap();
        assert!(s < 0.25 && s > 0.0, "smooth eases in: {s}");
        assert_eq!(l.value_at(2.0), Some(0.5), "and passes the middle");
        // A point inserted into a segment carries its shape; the shapes stay as long as the points.
        l.set_curve(1, Curve::Hold);
        let i = l.insert(6.0, 0.7, 8.0).unwrap();
        assert_eq!(l.curve_at(i), Curve::Hold);
        assert_eq!(l.curves.len(), l.points.len());
        assert!(l.remove(i) && l.curves.len() == l.points.len());
        assert_eq!(l.cut(3.9, 4.1), 1);
        assert_eq!(l.curves.len(), l.points.len());
        // Inserting on top of a point changes its value, outside the clip is clamped in, a value out of range too.
        let j = l.insert(0.001, 5.0, 8.0).unwrap();
        assert_eq!(j, 0);
        assert_eq!(l.points[0].1, 1.5, "the volume lane tops out at 1.5");
        assert_eq!(l.points.len(), 2);
        let k = l.insert(99.0, 0.1, 8.0).unwrap();
        assert_eq!(l.points[k].0, 8.0, "inside the clip");
    }

    #[test]
    fn a_dragged_point_stops_at_its_neighbours_and_the_range() {
        let mut l = AutoLane::new(&LaneId::device("Cutoff"));
        for (b, v) in [(0.0, 0.1), (2.0, 0.5), (4.0, 0.9)] {
            l.insert(b, v, 4.0);
        }
        l.move_point(1, 9.0, 3.0, 4.0);
        assert!(l.points[1].0 < 4.0 && l.points[1].0 > 3.9, "{:?}", l.points);
        assert_eq!(l.points[1].1, 1.0, "a dial lane is 0 to 1");
        l.move_point(1, -3.0, -3.0, 4.0);
        assert!(l.points[1].0 > 0.0 && l.points[1].1 == 0.0);
        assert!(l.points.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn a_recorded_move_is_smoothed_and_thinned_to_a_few_points() {
        // 400 jittery samples of a ramp up then down over 8 beats.
        let mut raw = Vec::new();
        for i in 0..400 {
            let b = i as f64 * 0.02;
            let ideal = if b < 4.0 { b as f32 / 4.0 } else { (8.0 - b) as f32 / 4.0 };
            let jitter = if i % 2 == 0 { 0.01 } else { -0.01 };
            raw.push((b, ideal + jitter));
        }
        let pts = thin_samples(&raw, (0.0, 1.0), 0.02, 64);
        assert!(pts.len() >= 3 && pts.len() < 20, "{} points", pts.len());
        assert_eq!(pts[0].0, 0.0);
        assert!((pts.last().unwrap().0 - 7.98).abs() < 0.05);
        // The thinned line stays near the move it came from.
        let l = AutoLane { param: AutoParam::Dev, dev: "x".into(), points: pts, curves: Vec::new() };
        for (b, v) in raw.iter().step_by(7) {
            assert!((l.value_at(*b).unwrap() - v).abs() < 0.06, "at {b}");
        }
        // Capped.
        assert!(thin_samples(&raw, (0.0, 1.0), 0.0, 10).len() <= 11);
        assert!(thin_samples(&[(0.0, 0.5)], (0.0, 1.0), 0.02, 8).len() == 1);
    }

    #[test]
    fn presets_make_the_shapes_they_name_inside_the_range() {
        let (up, _) = Preset::RampUp.generate(8.0, 1, 0.0, 1.0, 1);
        assert_eq!((up.first().unwrap().1, up.last().unwrap().1), (0.0, 1.0));
        let (dn, _) = Preset::RampDown.generate(8.0, 2, 0.2, 0.8, 1);
        assert!(dn.windows(2).all(|w| w[0].0 < w[1].0), "{dn:?}");
        let (tri, _) = Preset::Triangle.generate(8.0, 2, 0.0, 1.0, 1);
        assert_eq!(tri.iter().filter(|p| p.1 == 1.0).count(), 2, "two peaks");
        let (sine, sc) = Preset::Sine.generate(8.0, 1, 0.0, 1.0, 1);
        assert_eq!(sine.len(), sc.len());
        let l = AutoLane { param: AutoParam::Dev, dev: "x".into(), points: sine, curves: sc };
        assert!((l.value_at(4.0).unwrap() - 1.0).abs() < 0.02, "a sine peaks in the middle");
        assert!(l.value_at(0.0).unwrap() < 0.01 && l.value_at(8.0).unwrap() < 0.01);
        let (sq, cv) = Preset::Square.generate(8.0, 1, 0.0, 1.0, 1);
        assert!(cv.iter().all(|c| *c == Curve::Hold) && sq.len() == 2);
        let (r1, c1) = Preset::RandomSteps.generate(8.0, 2, 0.0, 1.0, 7);
        let (r2, _) = Preset::RandomSteps.generate(8.0, 2, 0.0, 1.0, 7);
        let (r3, _) = Preset::RandomSteps.generate(8.0, 2, 0.0, 1.0, 8);
        assert_eq!(r1, r2, "same seed, same steps");
        assert_ne!(r1, r3);
        assert!(r1.len() == 8 && c1.iter().all(|c| *c == Curve::Hold));
        for p in Preset::ALL {
            let (pts, cv) = p.generate(16.0, 16, 0.0, 1.0, 3);
            assert!(pts.len() <= MAX_LANE_POINTS && pts.len() == cv.len(), "{p:?}");
            assert!(pts.iter().all(|q| q.0 >= 0.0 && q.0 <= 16.0 && (0.0..=1.0).contains(&q.1)), "{p:?}");
        }
    }

    #[test]
    fn old_lane_data_still_loads_and_new_data_is_clamped_on_load() {
        // A project written before shapes, clip devices and dial lanes existed.
        let mut p = Project::default();
        p.new_midi_clip(0, 0, 1);
        let mut v: serde_json::Value = serde_json::from_str(&p.to_json()).unwrap();
        v["tracks"][0]["slots"][0]["auto"] = serde_json::json!([{"param": "Vol", "points": [[0.0, 0.5], [2.0, 1.0]]}, {"param": {"Mod": 1}, "points": [[1.0, 0.25]]}]);
        v["tracks"][0]["slots"][0].as_object_mut().unwrap().remove("device");
        let old = Project::from_json(&v.to_string()).unwrap();
        let c = old.clip(0, 0).unwrap();
        assert_eq!(c.device, None);
        assert_eq!(c.lane(AutoParam::Vol).unwrap().points, vec![(0.0, 0.5), (2.0, 1.0)]);
        assert_eq!(c.lane(AutoParam::Vol).unwrap().value_at(1.0), Some(0.75), "old lanes are linear");
        assert_eq!(c.lane(AutoParam::Mod(1)).unwrap().points.len(), 1);
        // A damaged new file: out of range values, points past the end, a lane with no name, a long device name.
        v["tracks"][0]["slots"][0]["auto"] = serde_json::json!([
            {"param": "Dev", "dev": "Cutoff", "points": [[9.0, 7.0], [1.0, -3.0], [1.0, 0.4]], "curves": ["Hold"]},
            {"param": "Dev", "dev": "", "points": [[0.0, 0.5]]},
            {"param": "Vol", "points": []},
            {"param": "Pan", "dev": "leftover", "points": [[0.5, 4.0]]}
        ]);
        v["tracks"][0]["slots"][0]["device"] = serde_json::json!("x".repeat(500));
        let fixed = Project::from_json(&v.to_string()).unwrap();
        let c = fixed.clip(0, 0).unwrap();
        assert_eq!(c.device.as_ref().unwrap().len(), 64);
        assert_eq!(c.auto.len(), 2, "empty and nameless lanes are dropped");
        let d = c.lane_id(&LaneId::device("Cutoff")).unwrap();
        assert_eq!(d.points.len(), 2, "one beat holds one point");
        assert!(d.points.iter().all(|q| q.0 <= 4.0 && (0.0..=1.0).contains(&q.1)), "{:?}", d.points);
        assert!(d.points.windows(2).all(|w| w[0].0 < w[1].0) && d.curves.len() == d.points.len());
        assert_eq!(c.lane(AutoParam::Pan).unwrap().points[0].1, 1.0, "pan clamps to its range");
        assert!(c.lane(AutoParam::Pan).unwrap().dev.is_empty());
    }

    #[test]
    fn a_clip_copy_carries_its_device_and_every_lane() {
        let mut p = Project::default();
        p.new_midi_clip(0, 0, 1);
        {
            let c = p.clip_mut(0, 0).unwrap();
            c.device = Some("Plaits".into());
            let l = c.lane_id_mut(&LaneId::device("Harmonics"));
            l.insert(1.0, 0.3, 4.0);
            l.insert(2.0, 0.9, 4.0);
            l.set_curve(0, Curve::Smooth);
        }
        let dup = p.duplicate(0, 0).unwrap();
        let (a, b) = (p.clip(0, 0).unwrap(), p.clip(0, dup).unwrap());
        assert_eq!(b.device.as_deref(), Some("Plaits"));
        assert_eq!(b.lane_id(&LaneId::device("Harmonics")).unwrap().points, a.lane_id(&LaneId::device("Harmonics")).unwrap().points);
        assert_eq!(b.lane_id(&LaneId::device("Harmonics")).unwrap().curve_at(0), Curve::Smooth);
        let back = Project::from_json(&p.to_json()).unwrap();
        assert_eq!(back.clip(0, dup).unwrap().device.as_deref(), Some("Plaits"));
        assert_eq!(back.clip(0, 0).unwrap().lane_id(&LaneId::device("Harmonics")).unwrap().curve_at(0), Curve::Smooth);
    }

    #[test]
    fn undo_and_redo_walk_snapshots() {
        let mut p = Project::default();
        let mut h = History::new();
        h.record(&p);
        p.bpm = 140.0;
        assert!(h.can_undo() && !h.can_redo());
        p = h.undo(&p).unwrap();
        assert_eq!(p.bpm, 120.0);
        p = h.redo(&p).unwrap();
        assert_eq!(p.bpm, 140.0);
        h.record(&p);
        assert!(!h.can_redo(), "a new edit drops the redo branch");
        for _ in 0..200 {
            h.record(&p);
        }
        assert!(h.undo.len() <= HISTORY);
    }

    #[test]
    fn audio_clip_lengths_come_from_the_sound_and_its_tempo() {
        let d = Arc::new(AudioData { samples: vec![0.0; 96_000], rate: 48_000 });
        let a = AudioClip::from_take(d, 1, 120.0);
        assert!((a.data_beats() - 4.0).abs() < 1e-9, "2 s at 120 BPM is 4 beats");
        assert_eq!(a.len_beats(), 4.0);
    }
}
