//! Arpeggiator with rhythm patterns, and a 32-step sequencer, both locked to a beat position.
//! `advance` is called once per audio block with the beat at the block start; it returns the note
//! events that fall in the block (fixed-size, no allocation).

pub const MAX_HELD: usize = 16;
pub const STEPS: usize = 32;
pub const ARP_PATTERNS: [&str; 8] = ["Up", "Down", "Up-Down", "Down-Up", "As played", "Random", "Chord", "Converge"];
/// Step lengths in beats.
pub const ARP_DIVS: [f32; 12] = [1.0, 0.75, 0.5, 0.375, 0.3333, 0.25, 0.1875, 0.1667, 0.125, 0.0833, 0.0625, 2.0];
pub const ARP_DIV_NAMES: [&str; 12] = ["1/4", "1/8 dot", "1/8", "1/16 dot", "1/8 trip", "1/16", "1/32 dot", "1/16 trip", "1/32", "1/32 trip", "1/64", "1/2"];
pub const RHYTHM_COUNT: usize = 16;
/// Sixteen-step rhythm patterns: (steps that sound, steps that are accented). Bit n = step n.
pub const RHYTHMS: [(u16, u16); RHYTHM_COUNT] = [
    (0xFFFF, 0x1111),
    (0x5555, 0x1111),
    (0xAAAA, 0x2222),
    (0x9249, 0x1041),
    (0xB6DB, 0x1111),
    (0x8888, 0x8888),
    (0xDDDD, 0x1111),
    (0x6DB6, 0x0820),
    (0xF0F0, 0x1010),
    (0xCCCC, 0x0404),
    (0xEEEE, 0x1111),
    (0xA5A5, 0x0101),
    (0x7777, 0x0111),
    (0xE4E4, 0x2121),
    (0xF5F5, 0x1111),
    (0xDFDF, 0x0101),
];
pub const RHYTHM_NAMES: [&str; RHYTHM_COUNT] = ["Straight", "Eighths", "Off-beats", "Tresillo", "Gallop", "Pulse", "Push", "Roll", "Halves", "Stutter", "Skip", "Clave", "Broken", "Swing", "Trot", "Spark"];

#[derive(Clone, Copy, Debug)]
pub struct SeqStep {
    pub on: bool,
    pub tie: bool,
    pub note: i8,
    pub vel: f32,
    pub gate: f32,
    pub lane: [f32; 2],
}

impl Default for SeqStep {
    fn default() -> Self {
        SeqStep { on: true, tie: false, note: 0, vel: 0.8, gate: 0.6, lane: [0.0; 2] }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ArpP {
    /// 0 off, 1 arpeggiator, 2 sequencer.
    pub mode: usize,
    pub pattern: usize,
    pub octaves: usize,
    pub div: usize,
    pub gate: f32,
    pub swing: f32,
    pub rhythm: usize,
    pub rhythm_on: bool,
    pub latch: bool,
    pub vel_fixed: f32,
    pub seq_len: usize,
    pub seq: [SeqStep; STEPS],
}

impl Default for ArpP {
    fn default() -> Self {
        ArpP { mode: 0, pattern: 0, octaves: 1, div: 5, gate: 0.6, swing: 0.0, rhythm: 0, rhythm_on: false, latch: false, vel_fixed: 0.0, seq_len: 16, seq: [SeqStep::default(); STEPS] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ev {
    pub on: bool,
    pub note: u8,
    pub vel: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Events {
    pub n: usize,
    pub ev: [Ev; 24],
}

impl Events {
    fn new() -> Events {
        Events { n: 0, ev: [Ev { on: false, note: 0, vel: 0.0 }; 24] }
    }
    fn push(&mut self, e: Ev) {
        if self.n < self.ev.len() {
            self.ev[self.n] = e;
            self.n += 1;
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = &Ev> {
        self.ev[..self.n].iter()
    }
}

pub struct Arp {
    held: [(u8, f32); MAX_HELD],
    nheld: usize,
    /// Notes physically down (for latch release).
    down: [u8; MAX_HELD],
    ndown: usize,
    step: usize,
    dir_up: bool,
    last_idx: i64,
    sounding: [(u8, f64); 8],
    nsound: usize,
    rng: u32,
    pub lane_out: [f32; 2],
    prev_beat: f64,
    primed: bool,
    pub cur_step: usize,
    fresh_latch: bool,
    next_k: i64,
}

impl Arp {
    pub fn new() -> Arp {
        Arp { held: [(0, 0.0); MAX_HELD], nheld: 0, down: [0; MAX_HELD], ndown: 0, step: 0, dir_up: true, last_idx: -1, sounding: [(0, 0.0); 8], nsound: 0, rng: 12345, lane_out: [0.0; 2], prev_beat: -1.0, primed: false, cur_step: 0, fresh_latch: false, next_k: 0 }
    }

    pub fn is_holding(&self) -> bool {
        self.nheld > 0
    }

    pub fn clear(&mut self) {
        self.nheld = 0;
        self.ndown = 0;
        self.step = 0;
        self.last_idx = -1;
        self.primed = false;
    }

    pub fn key_on(&mut self, p: &ArpP, note: u8, vel: f32) {
        if self.ndown < MAX_HELD {
            self.down[self.ndown] = note;
            self.ndown += 1;
        }
        if p.latch && self.fresh_latch {
            // first key after all were released starts a new latched chord
            self.nheld = 0;
        }
        self.fresh_latch = false;
        if self.nheld < MAX_HELD && !self.held[..self.nheld].iter().any(|h| h.0 == note) {
            self.held[self.nheld] = (note, vel);
            self.nheld += 1;
        }
        if self.nheld == 1 && !self.primed {
            self.step = 0;
            self.dir_up = true;
            self.last_idx = -1;
        }
    }

    pub fn key_off(&mut self, p: &ArpP, note: u8) {
        if let Some(i) = self.down[..self.ndown].iter().position(|&n| n == note) {
            for j in i..self.ndown - 1 {
                self.down[j] = self.down[j + 1];
            }
            self.ndown -= 1;
        }
        if p.latch {
            if self.ndown == 0 {
                self.fresh_latch = true;
            }
            return;
        }
        if let Some(i) = self.held[..self.nheld].iter().position(|h| h.0 == note) {
            for j in i..self.nheld - 1 {
                self.held[j] = self.held[j + 1];
            }
            self.nheld -= 1;
        }
    }

    fn rnd(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    /// The notes of the arpeggio pool for the pattern, expanded over octaves, in play order.
    fn pool(&self, p: &ArpP, out: &mut [(u8, f32); 64]) -> usize {
        let mut base = [(0u8, 0.0f32); MAX_HELD];
        let n = self.nheld;
        base[..n].copy_from_slice(&self.held[..n]);
        if p.pattern != 4 {
            base[..n].sort_by_key(|h| h.0);
        }
        let mut m = 0;
        let oct = p.octaves.clamp(1, 4);
        let mut push = |x: (u8, f32), out: &mut [(u8, f32); 64], m: &mut usize| {
            if *m < 64 {
                out[*m] = x;
                *m += 1;
            }
        };
        match p.pattern {
            1 => {
                for o in (0..oct).rev() {
                    for i in (0..n).rev() {
                        push(((base[i].0 as usize + 12 * o).min(127) as u8, base[i].1), out, &mut m);
                    }
                }
            }
            7 => {
                // converge: outermost notes first, working inward
                let (mut lo, mut hi) = (0i32, n as i32 - 1);
                let mut seq = [0usize; MAX_HELD];
                let mut k = 0;
                while lo <= hi {
                    seq[k] = lo as usize;
                    k += 1;
                    if lo != hi {
                        seq[k] = hi as usize;
                        k += 1;
                    }
                    lo += 1;
                    hi -= 1;
                }
                for o in 0..oct {
                    for &i in &seq[..k] {
                        push(((base[i].0 as usize + 12 * o).min(127) as u8, base[i].1), out, &mut m);
                    }
                }
            }
            _ => {
                for o in 0..oct {
                    for i in 0..n {
                        push(((base[i].0 as usize + 12 * o).min(127) as u8, base[i].1), out, &mut m);
                    }
                }
            }
        }
        m
    }

    fn next_arp_idx(&mut self, p: &ArpP, m: usize) -> usize {
        if m == 0 {
            return 0;
        }
        match p.pattern {
            2 | 3 => {
                // ping-pong without repeating the end notes
                if m == 1 {
                    return 0;
                }
                let start_up = p.pattern == 2;
                if self.last_idx < 0 {
                    self.dir_up = start_up;
                    self.last_idx = if start_up { 0 } else { m as i64 - 1 };
                    return self.last_idx as usize;
                }
                let mut i = self.last_idx + if self.dir_up { 1 } else { -1 };
                if i >= m as i64 {
                    self.dir_up = false;
                    i = m as i64 - 2;
                } else if i < 0 {
                    self.dir_up = true;
                    i = 1;
                }
                self.last_idx = i;
                i as usize
            }
            5 => {
                let r = self.rnd() as usize % m;
                self.last_idx = r as i64;
                r
            }
            _ => {
                let i = (self.last_idx + 1).rem_euclid(m as i64);
                self.last_idx = i;
                i as usize
            }
        }
    }

    fn flush_offs(&mut self, limit: f64, ev: &mut Events) {
        let mut i = 0;
        while i < self.nsound {
            if self.sounding[i].1 <= limit {
                ev.push(Ev { on: false, note: self.sounding[i].0, vel: 0.0 });
                self.sounding[i] = self.sounding[self.nsound - 1];
                self.nsound -= 1;
            } else {
                i += 1;
            }
        }
    }

    fn stop_all(&mut self, ev: &mut Events) {
        for i in 0..self.nsound {
            ev.push(Ev { on: false, note: self.sounding[i].0, vel: 0.0 });
        }
        self.nsound = 0;
    }

    fn sound(&mut self, ev: &mut Events, note: u8, vel: f32, off_at: f64) {
        if self.nsound < self.sounding.len() {
            self.sounding[self.nsound] = (note, off_at);
            self.nsound += 1;
        }
        ev.push(Ev { on: true, note, vel });
    }

    /// Process the block `[beat, end)`; the next block must start at exactly this `end`. `playing` False silences the arp.
    pub fn advance(&mut self, p: &ArpP, beat: f64, end: f64) -> Events {
        let mut ev = Events::new();
        if p.mode == 0 {
            self.stop_all(&mut ev);
            self.primed = false;
            return ev;
        }
        if self.prev_beat > beat + 0.001 || beat - self.prev_beat > 8.0 {
            self.primed = false;
        }
        self.prev_beat = beat;
        if self.nheld == 0 {
            self.stop_all(&mut ev);
            self.primed = false;
            self.step = 0;
            self.last_idx = -1;
            return ev;
        }
        let len = ARP_DIVS[p.div.min(ARP_DIVS.len() - 1)] as f64;
        // `next_k` is the next grid step not yet fired, so a boundary never double-fires or drops one
        if !self.primed {
            self.primed = true;
            self.next_k = (beat / len - 1e-6).ceil() as i64;
        }
        let mut guard = 0;
        loop {
            let k = self.next_k;
            let swing = if k.rem_euclid(2) == 1 { p.swing as f64 * len * 0.5 } else { 0.0 };
            let t = k as f64 * len + swing;
            if t >= end || guard > 64 {
                break;
            }
            self.next_k += 1;
            guard += 1;
            self.flush_offs(t, &mut ev);
            if t >= beat - 1e-6 {
                self.fire(p, k, t, len, &mut ev);
            }
        }
        self.flush_offs(end, &mut ev);
        ev
    }

    fn fire(&mut self, p: &ArpP, k: i64, t: f64, len: f64, ev: &mut Events) {
        let gate_len = len * p.gate.clamp(0.02, 1.0) as f64;
        if p.mode == 2 {
            // sequencer: root is the lowest held note
            let n = p.seq_len.clamp(1, STEPS);
            let si = (k.rem_euclid(n as i64)) as usize;
            self.cur_step = si;
            let st = p.seq[si];
            self.lane_out = st.lane;
            if !st.on {
                return;
            }
            let mut root = 127u8;
            for h in &self.held[..self.nheld] {
                root = root.min(h.0);
            }
            let note = (root as i32 + st.note as i32).clamp(0, 127) as u8;
            // a tied previous step keeps sounding: extend instead of retriggering
            let prev = p.seq[(si + n - 1) % n];
            if prev.on && prev.tie && self.nsound > 0 {
                let ln = len * st.gate.clamp(0.02, 1.0) as f64;
                for s in self.sounding[..self.nsound].iter_mut() {
                    s.1 = t + if st.tie { len * 1.01 } else { ln };
                }
                return;
            }
            // free any earlier sounding note first
            for i in 0..self.nsound {
                ev.push(Ev { on: false, note: self.sounding[i].0, vel: 0.0 });
            }
            self.nsound = 0;
            let off = if st.tie { t + len * 1.01 } else { t + len * st.gate.clamp(0.02, 1.0) as f64 };
            self.sound(ev, note, st.vel, off);
            return;
        }
        // arpeggiator
        let si = (k.rem_euclid(16)) as usize;
        let (mask, acc) = RHYTHMS[p.rhythm.min(RHYTHM_COUNT - 1)];
        let accent = p.rhythm_on && (acc >> si) & 1 == 1;
        if p.rhythm_on && (mask >> si) & 1 == 0 {
            return;
        }
        let mut pool = [(0u8, 0.0f32); 64];
        let m = self.pool(p, &mut pool);
        if m == 0 {
            return;
        }
        for i in 0..self.nsound {
            ev.push(Ev { on: false, note: self.sounding[i].0, vel: 0.0 });
        }
        self.nsound = 0;
        let vel_of = |v: f32| -> f32 {
            let b = if p.vel_fixed > 0.01 { p.vel_fixed } else { v };
            if p.rhythm_on { if accent { (b * 1.15).min(1.0) } else { b * 0.75 } } else { b }
        };
        if p.pattern == 6 {
            let mut seen = 0;
            for (nt, v) in pool[..m].iter() {
                if seen >= 8 {
                    break;
                }
                self.sound(ev, *nt, vel_of(*v), t + gate_len);
                seen += 1;
            }
            return;
        }
        let idx = self.next_arp_idx(p, m);
        let (nt, v) = pool[idx];
        self.sound(ev, nt, vel_of(v), t + gate_len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(a: &mut Arp, p: &ArpP, beats: f64, block: f64) -> Vec<(f64, Ev)> {
        let mut out = vec![];
        let n = (beats / block).round() as usize;
        for i in 0..n {
            let (b, e) = (i as f64 * block, (i + 1) as f64 * block);
            for ev in a.advance(p, b, e).iter() {
                out.push((b, *ev));
            }
        }
        out
    }
    fn ons(v: &[(f64, Ev)]) -> Vec<u8> {
        v.iter().filter(|x| x.1.on).map(|x| x.1.note).collect()
    }

    fn chord(a: &mut Arp, p: &ArpP, notes: &[u8]) {
        for &n in notes {
            a.key_on(p, n, 0.8);
        }
    }

    #[test]
    fn up_down_and_updown_patterns_and_octaves() {
        let mut p = ArpP { mode: 1, div: 5, ..ArpP::default() };
        let mut a = Arp::new();
        chord(&mut a, &p, &[64, 60, 67]);
        assert_eq!(ons(&collect(&mut a, &p, 1.5, 0.02))[..6], [60, 64, 67, 60, 64, 67]);
        p.pattern = 1;
        let mut a = Arp::new();
        chord(&mut a, &p, &[64, 60, 67]);
        assert_eq!(ons(&collect(&mut a, &p, 1.0, 0.02))[..4], [67, 64, 60, 67]);
        p.pattern = 2;
        let mut a = Arp::new();
        chord(&mut a, &p, &[60, 64, 67]);
        assert_eq!(ons(&collect(&mut a, &p, 2.0, 0.02))[..8], [60, 64, 67, 64, 60, 64, 67, 64]);
        p.pattern = 0;
        p.octaves = 2;
        let mut a = Arp::new();
        chord(&mut a, &p, &[60, 64]);
        assert_eq!(ons(&collect(&mut a, &p, 1.5, 0.02))[..5], [60, 64, 72, 76, 60]);
        p.pattern = 4;
        p.octaves = 1;
        let mut a = Arp::new();
        chord(&mut a, &p, &[67, 60, 64]);
        assert_eq!(ons(&collect(&mut a, &p, 1.0, 0.02))[..3], [67, 60, 64]);
        p.pattern = 7;
        let mut a = Arp::new();
        chord(&mut a, &p, &[60, 62, 64, 67]);
        assert_eq!(ons(&collect(&mut a, &p, 1.0, 0.02))[..4], [60, 67, 62, 64]);
    }

    #[test]
    fn tempo_grid_gate_and_swing() {
        let p = ArpP { mode: 1, div: 5, gate: 0.5, ..ArpP::default() };
        let mut a = Arp::new();
        chord(&mut a, &p, &[60]);
        let ev = collect(&mut a, &p, 2.0, 0.05);
        let n = ev.iter().filter(|x| x.1.on).count();
        assert_eq!(n, 8, "four 1/16 per beat for two beats");
        // gate is half a step: the off comes before the next on
        let first_on = ev.iter().find(|x| x.1.on).unwrap().0;
        let first_off = ev.iter().find(|x| !x.1.on).unwrap().0;
        assert!((first_off - first_on - 0.125).abs() < 0.06, "{first_on} {first_off}");
        let p2 = ArpP { swing: 0.5, ..p };
        let mut a = Arp::new();
        chord(&mut a, &p2, &[60]);
        let on_t: Vec<f64> = collect(&mut a, &p2, 1.0, 0.01).iter().filter(|x| x.1.on).map(|x| x.0).collect();
        assert!(on_t[1] - on_t[0] > 0.25 + 0.03, "swung second step is later: {on_t:?}");
    }

    #[test]
    fn chord_mode_plays_all_notes_together_and_rhythm_masks_steps() {
        let p = ArpP { mode: 1, pattern: 6, div: 2, ..ArpP::default() };
        let mut a = Arp::new();
        chord(&mut a, &p, &[60, 64, 67]);
        let ev = collect(&mut a, &p, 1.0, 0.05);
        let first = ev.iter().filter(|x| x.1.on).take(3).map(|x| x.0).collect::<Vec<_>>();
        assert!(first.iter().all(|t| (t - first[0]).abs() < 1e-9));
        let q = ArpP { mode: 1, div: 5, rhythm_on: true, rhythm: 1, ..ArpP::default() }; // 0x5555: every other step
        let mut a = Arp::new();
        chord(&mut a, &q, &[60]);
        let n = collect(&mut a, &q, 4.0, 0.05).iter().filter(|x| x.1.on).count();
        assert_eq!(n, 8, "half of the 16 sixteenths in 4 beats");
    }

    #[test]
    fn latch_keeps_the_chord_and_a_new_chord_replaces_it() {
        let p = ArpP { mode: 1, div: 5, latch: true, ..ArpP::default() };
        let mut a = Arp::new();
        chord(&mut a, &p, &[60, 64]);
        a.key_off(&p, 60);
        a.key_off(&p, 64);
        assert!(a.is_holding());
        assert!(!ons(&collect(&mut a, &p, 1.0, 0.05)).is_empty());
        a.key_on(&p, 72, 0.8);
        let o = ons(&collect(&mut a, &p, 1.0, 0.05));
        assert!(o.iter().all(|&n| n == 72), "{o:?}");
    }

    #[test]
    fn releasing_all_keys_stops_the_arp_and_sends_note_offs() {
        let p = ArpP { mode: 1, div: 5, gate: 1.0, ..ArpP::default() };
        let mut a = Arp::new();
        chord(&mut a, &p, &[60]);
        let mut sounding = 0i32;
        for i in 0..20 {
            for e in a.advance(&p, i as f64 * 0.05, (i + 1) as f64 * 0.05).iter() {
                sounding += if e.on { 1 } else { -1 };
            }
        }
        a.key_off(&p, 60);
        for e in a.advance(&p, 1.0, 1.05).iter() {
            sounding += if e.on { 1 } else { -1 };
        }
        assert_eq!(sounding, 0);
    }

    #[test]
    fn sequencer_plays_steps_relative_to_the_lowest_key_with_ties_and_lanes() {
        let mut p = ArpP { mode: 2, div: 5, seq_len: 4, ..ArpP::default() };
        for (i, n) in [0i8, 7, 12, 3].iter().enumerate() {
            p.seq[i].note = *n;
            p.seq[i].lane = [i as f32 * 0.25, 1.0 - i as f32 * 0.25];
        }
        p.seq[1].on = false;
        let mut a = Arp::new();
        chord(&mut a, &p, &[60, 67]);
        let notes = ons(&collect(&mut a, &p, 1.5, 0.02));
        assert_eq!(notes[..3], [60, 72, 63], "step 2 is a rest");
        assert_eq!(notes[3], 60, "wraps after 4 steps");
        // tie: the second note is not retriggered
        p.seq[1].on = true;
        p.seq[0].tie = true;
        let mut a = Arp::new();
        chord(&mut a, &p, &[60]);
        let ev = collect(&mut a, &p, 0.5, 0.01);
        let on = ev.iter().filter(|x| x.1.on).count();
        assert_eq!(on, 1, "tied step 1 extends step 0: {on}");
        let _ = a.lane_out;
    }

    #[test]
    fn transport_jump_does_not_flood_events() {
        let p = ArpP { mode: 1, div: 8, ..ArpP::default() };
        let mut a = Arp::new();
        chord(&mut a, &p, &[60]);
        a.advance(&p, 100.0, 100.01);
        let e = a.advance(&p, 3.0, 3.01);
        assert!(e.n <= 2);
    }
}
