//! The note machinery: the shared arpeggiator, the 16-step pattern sequencer and the sample-exact event queue they feed.
//! Time is the transport's beat. A step lands at `k / steps_per_beat` beats, odd steps pushed later by the swing, and
//! `Grid` turns that into the sample offset inside a block; nothing here allocates.

use super::dsp::Rng;
use super::m_boom::{LANES, LANE_NOTES};
use super::params::*;

/// The beat of step `k` at `spb` steps per beat; odd steps are late by `swing` (0..0.5) of a step.
#[inline]
pub fn step_beat(k: i64, spb: f64, swing: f64) -> f64 {
    k as f64 / spb + if k.rem_euclid(2) == 1 { swing / spb } else { 0.0 }
}

/// Walks a step grid across blocks: given the beat range of a block it yields each step that starts inside it, with
/// its sample offset, firing every step exactly once and re-priming when the transport restarts.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    next: i64,
    primed: bool,
    epoch: u64,
    spb: f64,
}

impl Default for Grid {
    fn default() -> Self {
        Grid { next: 0, primed: false, epoch: 0, spb: 4.0 }
    }
}

impl Grid {
    pub fn reset(&mut self) {
        self.primed = false;
    }

    /// The next step due before the end of the block, as (step, offset in samples from the block start), or None.
    /// `beat0`: beat at the first sample; `bps`: beats per sample; `frames`: block length.
    pub fn poll(&mut self, epoch: u64, beat0: f64, bps: f64, frames: usize, spb: f64, swing: f64) -> Option<(i64, usize)> {
        if !self.primed || epoch != self.epoch || (spb - self.spb).abs() > 1e-9 {
            self.primed = true;
            self.epoch = epoch;
            self.spb = spb;
            // the first step at or after this beat
            let mut k = (beat0 * spb - 1e-7).ceil() as i64;
            while k > 0 && step_beat(k - 1, spb, swing) >= beat0 - 1e-9 {
                k -= 1;
            }
            self.next = k;
        }
        let end = beat0 + frames as f64 * bps;
        let b = step_beat(self.next, spb, swing);
        if b < end - 1e-12 {
            let off = (((b - beat0) / bps) - 1e-9).ceil().max(0.0) as usize;
            let k = self.next;
            self.next += 1;
            return Some((k, off.min(frames.saturating_sub(1))));
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    On { note: u8, vel: f32, legato: bool, accent: bool, src: Src },
    Off { note: u8, src: Src },
    Pump,
    /// a step started (for the screen and the step-clock output): the index 0..15
    Step { idx: u8 },
}

/// Where a note came from, so the processor can route it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Src {
    Keys,
    Seq,
    Drum,
}

#[derive(Clone, Copy, Debug)]
pub struct Ev {
    /// absolute sample position
    pub at: i64,
    pub kind: Kind,
}

pub const QCAP: usize = 256;

/// A sorted event queue in a fixed array.
pub struct Queue {
    ev: [Ev; QCAP],
    n: usize,
}

impl Queue {
    pub fn new() -> Self {
        Queue { ev: [Ev { at: 0, kind: Kind::Pump }; QCAP], n: 0 }
    }
    pub fn clear(&mut self) {
        self.n = 0;
    }
    pub fn len(&self) -> usize {
        self.n
    }
    /// Inserts keeping time order (events at the same time keep their insertion order). A full queue drops the event.
    pub fn push(&mut self, e: Ev) -> bool {
        if self.n >= QCAP {
            return false;
        }
        let mut i = self.n;
        while i > 0 && self.ev[i - 1].at > e.at {
            self.ev[i] = self.ev[i - 1];
            i -= 1;
        }
        self.ev[i] = e;
        self.n += 1;
        true
    }
    /// The time of the earliest event.
    pub fn next_at(&self) -> Option<i64> {
        if self.n > 0 { Some(self.ev[0].at) } else { None }
    }
    /// Removes and returns the earliest event if it is due before `limit`.
    pub fn pop_before(&mut self, limit: i64) -> Option<Ev> {
        if self.n > 0 && self.ev[0].at < limit {
            let e = self.ev[0];
            self.ev.copy_within(1..self.n, 0);
            self.n -= 1;
            Some(e)
        } else {
            None
        }
    }
    /// Removes every pending note-off of `src` and returns their notes via the callback (used when stopping).
    pub fn drain_offs(&mut self, mut f: impl FnMut(u8, Src)) {
        let mut w = 0;
        for r in 0..self.n {
            match self.ev[r].kind {
                Kind::Off { note, src } => f(note, src),
                _ => {
                    self.ev[w] = self.ev[r];
                    w += 1;
                }
            }
        }
        self.n = w;
    }
}

// ---------------------------------------------------------------- the arpeggiator

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArpMode {
    Off,
    Up,
    Down,
    UpDown,
    Random,
    AsPlayed,
    Chord,
}

impl ArpMode {
    pub fn from_index(i: usize) -> ArpMode {
        match i {
            1 => ArpMode::Up,
            2 => ArpMode::Down,
            3 => ArpMode::UpDown,
            4 => ArpMode::Random,
            5 => ArpMode::AsPlayed,
            6 => ArpMode::Chord,
            _ => ArpMode::Off,
        }
    }
}

pub const MAXN: usize = 16;

/// A set of notes (at most 64: 16 held notes over four octaves).
#[derive(Clone, Copy)]
pub struct Notes {
    pub n: [u8; 64],
    pub len: usize,
}
impl Notes {
    pub fn new() -> Self {
        Notes { n: [0; 64], len: 0 }
    }
    pub fn push(&mut self, x: u8) {
        if self.len < 64 {
            self.n[self.len] = x;
            self.len += 1;
        }
    }
    pub fn as_slice(&self) -> &[u8] {
        &self.n[..self.len]
    }
}

pub struct Arp {
    /// notes in the order they were pressed
    held: [u8; MAXN],
    n: usize,
    /// keys physically down
    down: [bool; 128],
    down_count: usize,
    idx: usize,
    rng: Rng,
    /// the notes the last step played, to turn off
    pub sounding: Notes,
    pub latch: bool,
}

impl Arp {
    pub fn new() -> Self {
        Arp { held: [0; MAXN], n: 0, down: [false; 128], down_count: 0, idx: 0, rng: Rng::new(123), sounding: Notes::new(), latch: false }
    }

    pub fn reset(&mut self) {
        self.idx = 0;
    }

    pub fn clear(&mut self) {
        self.n = 0;
        self.down = [false; 128];
        self.down_count = 0;
        self.idx = 0;
    }

    pub fn position(&self) -> usize {
        self.idx
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    pub fn held(&self) -> &[u8] {
        &self.held[..self.n]
    }

    pub fn key_on(&mut self, note: u8) {
        let k = (note & 127) as usize;
        if self.latch && self.down_count == 0 && self.n > 0 {
            // a fresh chord replaces the latched one
            self.n = 0;
        }
        if !self.down[k] {
            self.down[k] = true;
            self.down_count += 1;
        }
        if !self.held[..self.n].contains(&note) {
            if self.n == MAXN {
                self.held.copy_within(1.., 0);
                self.n -= 1;
            }
            self.held[self.n] = note;
            self.n += 1;
        }
    }

    pub fn key_off(&mut self, note: u8) {
        let k = (note & 127) as usize;
        if self.down[k] {
            self.down[k] = false;
            self.down_count -= 1;
        }
        if !self.latch {
            if let Some(i) = self.held[..self.n].iter().position(|x| *x == note) {
                self.held.copy_within(i + 1..self.n, i);
                self.n -= 1;
            }
        }
    }

    /// Turning latch off releases anything that is not physically down.
    pub fn set_latch(&mut self, on: bool) {
        if self.latch && !on {
            let mut w = 0;
            for r in 0..self.n {
                if self.down[self.held[r] as usize & 127] {
                    self.held[w] = self.held[r];
                    w += 1;
                }
            }
            self.n = w;
        }
        self.latch = on;
    }

    /// The notes of the sequence for this mode and octave range (one full cycle).
    pub fn cycle(&self, mode: ArpMode, octs: usize) -> Notes {
        let mut base = [0u8; MAXN];
        base[..self.n].copy_from_slice(&self.held[..self.n]);
        let mut out = Notes::new();
        if self.n == 0 {
            return out;
        }
        let asc = {
            let mut s = base;
            s[..self.n].sort_unstable();
            s
        };
        let octs = octs.clamp(1, 4);
        let shifted = |o: usize, x: u8| (x as usize + 12 * o).min(127) as u8;
        match mode {
            ArpMode::Up | ArpMode::Random => {
                for o in 0..octs {
                    for i in 0..self.n {
                        out.push(shifted(o, asc[i]));
                    }
                }
            }
            ArpMode::Down => {
                for o in (0..octs).rev() {
                    for i in (0..self.n).rev() {
                        out.push(shifted(o, asc[i]));
                    }
                }
            }
            ArpMode::UpDown => {
                let mut up = Notes::new();
                for o in 0..octs {
                    for i in 0..self.n {
                        up.push(shifted(o, asc[i]));
                    }
                }
                for x in up.as_slice() {
                    out.push(*x);
                }
                if up.len > 2 {
                    for j in (1..up.len - 1).rev() {
                        out.push(up.n[j]);
                    }
                }
            }
            ArpMode::AsPlayed => {
                for o in 0..octs {
                    for i in 0..self.n {
                        out.push(shifted(o, base[i]));
                    }
                }
            }
            ArpMode::Chord | ArpMode::Off => {
                for i in 0..self.n {
                    out.push(asc[i]);
                }
            }
        }
        out
    }

    /// The notes to play on the next step (one note, or the whole chord in CHORD mode).
    pub fn next(&mut self, mode: ArpMode, octs: usize) -> Notes {
        let cyc = self.cycle(mode, octs);
        let mut out = Notes::new();
        if cyc.len == 0 {
            return out;
        }
        match mode {
            ArpMode::Chord => {
                // the chord, climbing an octave each step through the range
                let o = self.idx % octs.clamp(1, 4);
                for x in cyc.as_slice() {
                    out.push((*x as usize + 12 * o).min(127) as u8);
                }
            }
            ArpMode::Random => {
                let i = (self.rng.unit() * cyc.len as f32) as usize % cyc.len;
                out.push(cyc.n[i]);
            }
            _ => out.push(cyc.n[self.idx % cyc.len]),
        }
        self.idx = self.idx.wrapping_add(1);
        out
    }
}

// ---------------------------------------------------------------- the pattern sequencer

/// One step of the melodic pattern, unpacked from its two stored values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub note: u8,
    pub on: bool,
    pub accent: bool,
    pub slide: bool,
    pub tie: bool,
    /// 1..4
    pub ratchet: u8,
}

pub fn unpack_step(note: f32, flags: f32) -> Step {
    let n = real_k(PKind::Note(0, 127), note) as u8;
    let f = real_k(PKind::Bits(63), flags) as u32;
    Step { note: n, on: f & F_ON != 0, accent: f & F_ACC != 0, slide: f & F_SLIDE != 0, tie: f & F_TIE != 0, ratchet: ((f >> F_RATCH_SHIFT) & 3) as u8 + 1 }
}

pub fn pack_flags(s: &Step) -> f32 {
    let f = (if s.on { F_ON } else { 0 }) | (if s.accent { F_ACC } else { 0 }) | (if s.slide { F_SLIDE } else { 0 }) | (if s.tie { F_TIE } else { 0 }) | (((s.ratchet.clamp(1, 4) - 1) as u32) << F_RATCH_SHIFT);
    f as f32 / 63.0
}

/// A pattern as the sequencer reads it.
#[derive(Clone, Copy)]
pub struct Pattern {
    pub steps: [Step; 16],
    pub len: usize,
    pub lanes: [u16; LANES],
    pub acc: u16,
}

impl Pattern {
    pub fn from_params(n: &[f32]) -> Pattern {
        let steps = std::array::from_fn(|i| unpack_step(n[PAT_NOTE + i], n[PAT_FLAG + i]));
        let lanes = std::array::from_fn(|i| real_k(PKind::Bits(65535), n[DR_LANE + i]) as u16);
        Pattern { steps, len: real(S_LEN, n[S_LEN]) as usize, lanes, acc: real_k(PKind::Bits(65535), n[DR_ACC]) as u16 }
    }
}

/// What a melodic step asks for, as events relative to the step start: (offset in samples, kind).
/// `step_len`: samples in a full step; `gate`: gate as a fraction of the step; `shift`: semitones added to the note.
pub fn melodic_events(p: &Pattern, step: i64, step_len: f64, gate: f32, shift: i32, prev_tied: bool, out: &mut [(i64, Kind); 12]) -> (usize, bool) {
    let idx = (step.rem_euclid(p.len.max(1) as i64)) as usize;
    let s = p.steps[idx];
    let mut n = 0;
    out[n] = (0, Kind::Step { idx: idx as u8 });
    n += 1;
    if !s.on {
        return (n, false);
    }
    let next = p.steps[(idx + 1) % p.len.max(1)];
    let extend = s.tie || (next.on && next.slide);
    let note = (s.note as i32 + shift).clamp(0, 127) as u8;
    let vel = if s.accent { 1.0 } else { 0.78 };
    let legato = prev_tied || s.slide;
    let r = if extend { 1 } else { s.ratchet.max(1) as i64 };
    let sub = step_len / r as f64;
    for k in 0..r {
        let at = (k as f64 * sub).round() as i64;
        out[n] = (at, Kind::On { note, vel, legato: legato && k == 0, accent: s.accent, src: Src::Seq });
        n += 1;
        let len = if extend { step_len * 1.03 } else { (sub * gate as f64).max(2.0) };
        out[n] = (at + len.round() as i64, Kind::Off { note, src: Src::Seq });
        n += 1;
    }
    (n, s.tie)
}

/// The drum hits of a step: (lane, accent).
pub fn drum_hits(p: &Pattern, step: i64) -> ([(u8, bool); LANES], usize) {
    let idx = (step.rem_euclid(p.len.max(1) as i64)) as usize;
    let mut out = [(0u8, false); LANES];
    let mut n = 0;
    for l in 0..LANES {
        if p.lanes[l] & (1 << idx) != 0 {
            out[n] = (LANE_NOTES[l], p.acc & (1 << idx) != 0);
            n += 1;
        }
    }
    (out, n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_fires_each_step_once_at_the_exact_sample() {
        // 120 bpm at 48 kHz: a sixteenth is 6000 samples. Blocks of 512.
        let sr = 48_000.0f64;
        let bps = 120.0 / 60.0 / sr;
        let spb = 4.0;
        let mut g = Grid::default();
        let mut fired = Vec::new();
        let mut abs = 0i64;
        for _ in 0..400 {
            let beat0 = abs as f64 * bps;
            while let Some((k, off)) = g.poll(1, beat0, bps, 512, spb, 0.0) {
                fired.push((k, abs + off as i64));
            }
            abs += 512;
        }
        assert!(fired.len() > 30);
        for (i, (k, at)) in fired.iter().enumerate() {
            assert_eq!(*k, i as i64);
            assert_eq!(*at, i as i64 * 6000, "step {k}");
        }
    }

    #[test]
    fn swing_delays_odd_steps_by_the_given_fraction() {
        let spb = 4.0;
        assert_eq!(step_beat(2, spb, 0.33), 0.5);
        assert!((step_beat(1, spb, 0.5) - (0.25 + 0.125)).abs() < 1e-12);
        assert!((step_beat(3, spb, 0.0) - 0.75).abs() < 1e-12);
    }

    #[test]
    fn queue_keeps_time_order_and_pops_only_due_events() {
        let mut q = Queue::new();
        for (t, n) in [(30, 1u8), (10, 2), (20, 3), (10, 4)] {
            q.push(Ev { at: t, kind: Kind::Off { note: n, src: Src::Keys } });
        }
        assert_eq!(q.next_at(), Some(10));
        let order: Vec<u8> = std::iter::from_fn(|| q.pop_before(25)).map(|e| if let Kind::Off { note, .. } = e.kind { note } else { 0 }).collect();
        assert_eq!(order, vec![2, 4, 3]);
        assert_eq!(q.len(), 1);
    }

    #[test]
    fn arp_modes_walk_the_held_notes() {
        let mut a = Arp::new();
        for n in [64u8, 60, 67] {
            a.key_on(n);
        }
        let seq = |m: ArpMode, o: usize, a: &Arp| a.cycle(m, o).as_slice().to_vec();
        assert_eq!(seq(ArpMode::Up, 1, &a), vec![60, 64, 67]);
        assert_eq!(seq(ArpMode::Down, 1, &a), vec![67, 64, 60]);
        assert_eq!(seq(ArpMode::UpDown, 1, &a), vec![60, 64, 67, 64]);
        assert_eq!(seq(ArpMode::AsPlayed, 1, &a), vec![64, 60, 67]);
        assert_eq!(seq(ArpMode::Up, 2, &a), vec![60, 64, 67, 72, 76, 79]);
        let mut b = Arp::new();
        for n in [60u8, 64, 67] {
            b.key_on(n);
        }
        let first: Vec<u8> = (0..4).map(|_| b.next(ArpMode::Up, 1).n[0]).collect();
        assert_eq!(first, vec![60, 64, 67, 60]);
        let chord = b.next(ArpMode::Chord, 1);
        assert_eq!(chord.as_slice(), &[60, 64, 67]);
    }

    #[test]
    fn latch_keeps_the_chord_until_a_new_one_starts() {
        let mut a = Arp::new();
        a.set_latch(true);
        a.key_on(60);
        a.key_on(64);
        a.key_off(60);
        a.key_off(64);
        assert_eq!(a.held(), &[60, 64]);
        a.key_on(67);
        assert_eq!(a.held(), &[67]);
        a.set_latch(false);
        a.key_off(67);
        assert!(a.is_empty());
    }

    #[test]
    fn steps_pack_and_unpack() {
        let s = Step { note: 43, on: true, accent: true, slide: false, tie: true, ratchet: 3 };
        let back = unpack_step(norm_of(PKind::Note(0, 127), 43.0), pack_flags(&s));
        assert_eq!(back, s);
    }

    #[test]
    fn slide_and_tie_extend_the_gate_and_ratchets_split_the_step() {
        let mut p = Pattern { steps: [Step { note: 36, on: true, accent: false, slide: false, tie: false, ratchet: 1 }; 16], len: 16, lanes: [0; LANES], acc: 0 };
        p.steps[1].slide = true;
        let mut out = [(0i64, Kind::Pump); 12];
        let (n, _) = melodic_events(&p, 0, 6000.0, 0.5, 0, false, &mut out);
        // step 0 is followed by a slide: the note is held past the step so the next one can glide in
        let off = out[..n].iter().find_map(|(t, k)| if let Kind::Off { .. } = k { Some(*t) } else { None }).unwrap();
        assert!(off > 6000);
        p.steps[1].slide = false;
        p.steps[0].ratchet = 4;
        let (n, _) = melodic_events(&p, 0, 6000.0, 0.5, 0, false, &mut out);
        let ons: Vec<i64> = out[..n].iter().filter_map(|(t, k)| if let Kind::On { .. } = k { Some(*t) } else { None }).collect();
        assert_eq!(ons, vec![0, 1500, 3000, 4500]);
    }
}
