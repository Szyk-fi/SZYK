//! What can be done to a pattern after it has been generated: rotate, reverse, mutate a little, freeze bars, copy and paste a
//! bar, double, morph from one pattern into another, undo and redo, edit one note, and write it out as a standard MIDI file.
//! All of it is deterministic (a mutation takes a seed) and keeps the promises `Pattern::tidy` makes.

use super::gens::Layers;
use super::model::*;

/// How far the swing pushes a note that sits on an odd step: `swing` 0 to 10, at 10 a triplet feel (two thirds of the pair).
pub fn swing_delay(t: u32, step: u32, swing: i32) -> u32 {
    if swing <= 0 || step == 0 || (t / step) % 2 == 0 {
        return 0;
    }
    (swing.min(10) as u32 * step) / 30
}

/// Turns the whole pattern by `steps` grid steps (negative: earlier); notes wrap round the loop and are clipped at its end.
pub fn rotate(p: &mut Pattern, steps: i32) {
    let len = p.len.max(1) as i64;
    let by = steps as i64 * p.step as i64;
    for n in p.notes.iter_mut() {
        n.t = (n.t as i64 + by).rem_euclid(len) as u32;
    }
    p.tidy(mono_all(p));
}

/// Plays the pattern backwards: each note keeps its length and ends where it used to start.
pub fn reverse(p: &mut Pattern) {
    let len = p.len;
    for n in p.notes.iter_mut() {
        n.t = len.saturating_sub(n.t + n.d).min(len.saturating_sub(1));
    }
    p.tidy(mono_all(p));
}

/// The mono flags a bare pattern edit uses: lead and bass are one voice each unless the pattern has overlapping lead notes.
fn mono_all(p: &Pattern) -> [bool; LANES] {
    let lead_overlap = {
        let l = p.lane_notes(0);
        l.iter().any(|a| l.iter().any(|b| a.t < b.t && b.t < a.end() && a.p != b.p))
    };
    [!lead_overlap, true, false, false]
}

/// A small, controlled change: about `amount` (0 to 1) of the notes of the lead and bass lanes step one scale step up or down or move
/// a step in time, a few velocities shift, and in the drums a ghost note appears or goes. At least one change is made when
/// there is anything to change. Returns how many notes changed.
pub fn mutate(p: &mut Pattern, seed: u64, amount: f32, lad: &Ladder) -> usize {
    let mut rng = Rng::new(mix(seed, 0x4D75));
    let tuned: Vec<usize> = (0..p.notes.len()).filter(|i| p.notes[*i].lane <= 1).collect();
    let mut changed = 0;
    let want = ((tuned.len() as f32 * amount.clamp(0.0, 1.0)).round() as usize).max(if tuned.is_empty() { 0 } else { 1 });
    for _ in 0..want {
        let i = tuned[rng.below(tuned.len() as u32) as usize];
        let n = &mut p.notes[i];
        match rng.below(3) {
            0 => n.p = lad.step(n.p as i32, if rng.chance(0.5) { 1 } else { -1 }).clamp(0, 127) as u8,
            1 => n.v = (n.v as i32 + (rng.sym() * 14.0) as i32).clamp(1, 127) as u8,
            _ => {
                let by = if rng.chance(0.5) { p.step as i64 } else { -(p.step as i64) };
                n.t = (n.t as i64 + by).rem_euclid(p.len.max(1) as i64) as u32;
            }
        }
        changed += 1;
    }
    // the drums: toggle one ghost hat
    if rng.chance(amount.clamp(0.0, 1.0)) && p.step > 0 {
        let steps = (p.len / p.step).max(1);
        let t = rng.below(steps) * p.step + p.step / 2 * (rng.below(2));
        if let Some(i) = p.notes.iter().position(|n| n.lane == 3 && n.p == HAT && n.t == t) {
            p.notes.remove(i);
        } else {
            let mut n = Note::new(3, t.min(p.len - 1), 12, HAT as i32, 42);
            n.prob = 70;
            p.notes.push(n);
        }
        changed += 1;
    }
    p.tidy(mono_all(p));
    changed
}

/// Keeps the notes of the bars in `mask` (bit b = bar b) as they were: the new pattern's notes that start there are replaced by the old ones.
pub fn freeze_bars(old: &Pattern, new: &mut Pattern, mask: u16) {
    if mask == 0 || old.bar != new.bar {
        return;
    }
    let bar = new.bar.max(1);
    let both = old.len.min(new.len);
    let frozen = move |t: u32| {
        let b = (t / bar).min(15);
        mask & (1 << b) != 0 && t < both
    };
    new.notes.retain(|n| !frozen(n.t));
    new.notes.extend(old.notes.iter().filter(|n| frozen(n.t)).copied());
    new.tidy(mono_all(new));
}

/// A bar's notes, with times from the bar's start.
pub fn copy_bar(p: &Pattern, bar: u32) -> Vec<Note> {
    let (a, b) = (bar * p.bar, (bar + 1) * p.bar);
    p.notes.iter().filter(|n| n.t >= a && n.t < b).map(|n| Note { t: n.t - a, ..*n }).collect()
}

/// Replaces bar `bar` with `clip` (as `copy_bar` made it).
pub fn paste_bar(p: &mut Pattern, bar: u32, clip: &[Note]) {
    let (a, b) = (bar * p.bar, (bar + 1) * p.bar);
    if a >= p.len {
        return;
    }
    p.notes.retain(|n| !(n.t >= a && n.t < b));
    p.notes.extend(clip.iter().filter(|n| n.t < p.bar).map(|n| Note { t: n.t + a, ..*n }));
    p.tidy(mono_all(p));
}

/// Repeats the pattern twice (as long as it stays within 16 bars). False when it is already too long.
pub fn double(p: &mut Pattern) -> bool {
    if p.len * 2 > MAX_BARS * p.bar.max(1) || p.len * 2 > 65535 {
        return false;
    }
    let (len, copy) = (p.len, p.notes.clone());
    p.notes.extend(copy.into_iter().map(|n| Note { t: n.t + len, ..n }));
    p.len *= 2;
    p.tidy(mono_all(p));
    true
}

/// Keeps the first half of the pattern.
pub fn halve(p: &mut Pattern) -> bool {
    if p.len < 2 * p.step.max(1) || p.len % 2 != 0 {
        return false;
    }
    p.len /= 2;
    if p.bar > p.len {
        p.bar = p.len;
    }
    p.tidy(mono_all(p));
    true
}

/// A pattern that passes from `a` to `b` over `bars` repeats of the pattern: the first is all `a`, the last all `b`, and between
/// them each note of either takes its turn by a fixed chance per note (so the same two patterns always morph the same way).
pub fn morph(a: &Pattern, b: &Pattern, repeats: u32, seed: u64, mono: [bool; LANES]) -> Pattern {
    let len = a.len.max(1);
    let n = repeats.clamp(1, (MAX_BARS * a.bar.max(1) / len).max(1));
    let mut out = Pattern { len: len * n, bar: a.bar, step: a.step, notes: Vec::new() };
    let h = |x: &Note, salt: u64| (mix(mix(seed, salt), (x.t as u64) << 24 | (x.p as u64) << 8 | x.lane as u64) >> 40) as f32 / (1u64 << 24) as f32;
    for k in 0..n {
        let f = if n == 1 { 0.5 } else { k as f32 / (n - 1) as f32 };
        for x in a.notes.iter().filter(|x| x.t < len) {
            if h(x, 1) >= f {
                out.notes.push(Note { t: x.t + k * len, ..*x });
            }
        }
        for y in b.notes.iter().filter(|y| y.t < len) {
            if h(y, 2) < f {
                out.notes.push(Note { t: y.t + k * len, ..*y });
            }
        }
    }
    out.tidy(mono);
    out
}

/// Adds a note at (`t`, `pitch`) in `lane`, or removes the one that is already there.
pub fn toggle_note(p: &mut Pattern, lane: usize, t: u32, pitch: i32, d: u32, vel: i32) -> bool {
    if t >= p.len {
        return false;
    }
    if let Some(i) = p.notes.iter().position(|n| n.lane as usize == lane && n.p as i32 == pitch && t >= n.t && t < n.end()) {
        p.notes.remove(i);
        return false;
    }
    p.notes.push(Note::new(lane, t, d.min(p.len - t).max(1), pitch, vel));
    p.tidy(mono_all(p));
    true
}

/// The note under (`t`, `pitch`) in `lane`, if any.
pub fn note_at(p: &Pattern, lane: usize, t: u32, pitch: i32) -> Option<usize> {
    p.notes.iter().position(|n| n.lane as usize == lane && n.p as i32 == pitch && t >= n.t && t < n.end())
}

/// Undo and redo of whole generations and edits.
#[derive(Clone, Debug)]
pub struct Snap {
    pub pat: Pattern,
    pub spec: Spec,
    pub layers: Layers,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Snap>,
    redo: Vec<Snap>,
}

pub const HISTORY_CAP: usize = 32;

impl History {
    /// Call before a change, with what is there now.
    pub fn push(&mut self, cur: Snap) {
        self.undo.push(cur);
        self.redo.clear();
        if self.undo.len() > HISTORY_CAP {
            self.undo.remove(0);
        }
    }
    pub fn undo(&mut self, cur: Snap) -> Option<Snap> {
        let s = self.undo.pop()?;
        self.redo.push(cur);
        Some(s)
    }
    pub fn redo(&mut self, cur: Snap) -> Option<Snap> {
        let s = self.redo.pop()?;
        self.undo.push(cur);
        Some(s)
    }
    pub fn depth(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }
}

// ---------------------------------------------------------------------------------------------- statistics for the views

/// How many notes there are per lane and the pitch span of the tuned lanes.
pub fn lane_counts(p: &Pattern) -> [usize; LANES] {
    std::array::from_fn(|l| p.count(l))
}

/// Pitch lowest and highest of the notes in `lane` (None for an empty lane).
pub fn pitch_span(p: &Pattern, lane: usize) -> Option<(u8, u8)> {
    let it = p.notes.iter().filter(|n| n.lane as usize == lane);
    let lo = it.clone().map(|n| n.p).min()?;
    let hi = it.map(|n| n.p).max()?;
    Some((lo, hi))
}

/// A heat map of the whole pattern: `cols` time columns by `rows` pitch rows (rows run from `lo` up), each cell the summed velocity of the
/// notes that start in it, 0 to 1 after scaling to the hottest cell.
pub fn heat(p: &Pattern, cols: usize, rows: usize, lo: u8, hi: u8) -> Vec<f32> {
    let mut g = vec![0.0f32; cols * rows];
    if cols == 0 || rows == 0 || p.len == 0 {
        return g;
    }
    let span = (hi.max(lo + 1) - lo) as f32 + 1.0;
    for n in &p.notes {
        if n.p < lo || n.p > hi {
            continue;
        }
        let c = ((n.t as u64 * cols as u64) / p.len as u64) as usize;
        let r = (((n.p - lo) as f32 / span) * rows as f32) as usize;
        g[r.min(rows - 1) * cols + c.min(cols - 1)] += n.v as f32;
    }
    let m = g.iter().cloned().fold(0.0, f32::max);
    if m > 0.0 {
        for x in g.iter_mut() {
            *x /= m;
        }
    }
    g
}

// ---------------------------------------------------------------------------------------------- the MIDI file

fn vlq(out: &mut Vec<u8>, mut v: u32) {
    let mut b = [0u8; 5];
    let mut n = 0;
    loop {
        b[n] = (v & 0x7F) as u8;
        v >>= 7;
        n += 1;
        if v == 0 {
            break;
        }
    }
    for i in (0..n).rev() {
        out.push(b[i] | if i > 0 { 0x80 } else { 0 });
    }
}

/// A standard MIDI file (format 1, 96 ticks to the quarter): a tempo and time signature track, then one track per lane that has notes.
/// Lead, bass and chords go out on channels 1 to 3, the drums on channel 10. The file plays what the pattern plays: the swing is in the
/// note times. Notes that play by chance are written as certain (a file has no chance).
pub fn midi_file(p: &Pattern, bpm: u32, meter: (u32, u32), swing: i32, name: &str) -> Vec<u8> {
    let mut f = Vec::new();
    let lanes: Vec<usize> = (0..LANES).filter(|l| p.count(*l) > 0).collect();
    f.extend_from_slice(b"MThd");
    f.extend_from_slice(&6u32.to_be_bytes());
    f.extend_from_slice(&1u16.to_be_bytes());
    f.extend_from_slice(&((lanes.len() + 1) as u16).to_be_bytes());
    f.extend_from_slice(&(PPQ as u16).to_be_bytes());
    let mut track = |events: Vec<u8>| {
        f.extend_from_slice(b"MTrk");
        f.extend_from_slice(&(events.len() as u32).to_be_bytes());
        f.extend_from_slice(&events);
    };
    // the tempo track
    let mut t0 = Vec::new();
    let nm = name.as_bytes();
    vlq(&mut t0, 0);
    t0.extend_from_slice(&[0xFF, 0x03, nm.len().min(60) as u8]);
    t0.extend_from_slice(&nm[..nm.len().min(60)]);
    vlq(&mut t0, 0);
    let us = (60_000_000u32 / bpm.clamp(20, 400)).to_be_bytes();
    t0.extend_from_slice(&[0xFF, 0x51, 0x03, us[1], us[2], us[3]]);
    vlq(&mut t0, 0);
    let den_pow = meter.1.max(1).trailing_zeros() as u8;
    t0.extend_from_slice(&[0xFF, 0x58, 0x04, meter.0.clamp(1, 255) as u8, den_pow, 24, 8]);
    vlq(&mut t0, p.len);
    t0.extend_from_slice(&[0xFF, 0x2F, 0x00]);
    track(t0);
    for l in lanes {
        let ch = if l == 3 { 9 } else { l as u8 };
        let mut ev: Vec<(u32, u8, u8, u8)> = Vec::new(); // (tick, order: 0 off 1 on, note, vel)
        for n in p.notes.iter().filter(|n| n.lane as usize == l) {
            let t = n.t + swing_delay(n.t, p.step, swing);
            ev.push((t, 1, n.p, n.v));
            ev.push((t + n.d, 0, n.p, 0));
        }
        ev.sort_by_key(|e| (e.0, e.1, e.2));
        let mut tr = Vec::new();
        let label = format!("{} {}", name, LANE_NAMES[l]);
        vlq(&mut tr, 0);
        tr.extend_from_slice(&[0xFF, 0x03, label.len().min(60) as u8]);
        tr.extend_from_slice(&label.as_bytes()[..label.len().min(60)]);
        let mut at = 0;
        for (t, on, note, vel) in ev {
            vlq(&mut tr, t - at);
            at = t;
            let status: u8 = (if on == 1 { 0x90 } else { 0x80 }) | ch;
            tr.extend_from_slice(&[status, note, vel]);
        }
        vlq(&mut tr, p.len.saturating_sub(at));
        tr.extend_from_slice(&[0xFF, 0x2F, 0x00]);
        track(tr);
    }
    f
}

/// A tiny reader for our own files, used by the tests and by nothing else: (lane's channel, tick, note, velocity, on) for every note event.
pub fn read_midi_notes(f: &[u8]) -> Option<Vec<(u8, u32, u8, u8, bool)>> {
    if f.len() < 14 || &f[0..4] != b"MThd" {
        return None;
    }
    let ntr = u16::from_be_bytes([f[10], f[11]]) as usize;
    let mut at = 14;
    let mut out = Vec::new();
    for _ in 0..ntr {
        if f.len() < at + 8 || &f[at..at + 4] != b"MTrk" {
            return None;
        }
        let n = u32::from_be_bytes([f[at + 4], f[at + 5], f[at + 6], f[at + 7]]) as usize;
        let body = f.get(at + 8..at + 8 + n)?;
        let (mut i, mut tick) = (0, 0u32);
        let mut status = 0u8;
        while i < body.len() {
            let mut dt = 0u32;
            loop {
                let b = *body.get(i)?;
                i += 1;
                dt = dt << 7 | (b & 0x7F) as u32;
                if b & 0x80 == 0 {
                    break;
                }
            }
            tick += dt;
            let b = *body.get(i)?;
            if b == 0xFF {
                let len = *body.get(i + 2)? as usize;
                i += 3 + len;
                continue;
            }
            if b & 0x80 != 0 {
                status = b;
                i += 1;
            }
            let (note, vel) = (*body.get(i)?, *body.get(i + 1)?);
            i += 2;
            out.push((status & 15, tick, note, vel, status & 0xF0 == 0x90));
        }
        at += 8 + n;
    }
    Some(out)
}
