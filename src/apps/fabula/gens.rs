//! The generators. `generate` turns a `Spec` (the settings, the seed among them) into a `Pattern` of up to four lanes
//! (LEAD, BASS, CHORDS, DRUMS) and a `GenInfo` that records HOW it was made, which the LAB view draws. Every random choice
//! comes from a generator seeded by the pattern seed, the lane and the lane's re-roll counter, so the same settings always
//! give the same notes, and re-rolling one lane leaves the others alone.
//!
//! Order of work: the chord progression (harmony layer), then the drums (the bass locks to the kick), the bass, the chords and
//! the lead. A locked lane keeps the notes it had; a frozen bar (see `ops::freeze_bars`) is kept by the caller.

use super::model::*;

/// Which lanes are held and the re-roll counters (lane 0 to 3, then the harmony layer).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layers {
    pub lock: [bool; 4],
    pub salt: [u32; 5],
}

/// One figure of a motif: where it starts and how long it lasts inside the motif, and its pitch as scale steps from the anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MN {
    pub off: u32,
    pub dur: u32,
    pub step: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tr {
    Orig,
    Transpose(i32),
    Invert,
    Retro,
    Augment,
    Diminish,
    Sequence(i32),
    Ornament,
}

impl Tr {
    pub fn label(&self) -> String {
        match self {
            Tr::Orig => "A".into(),
            Tr::Transpose(k) => format!("A {k:+}"),
            Tr::Invert => "A INV".into(),
            Tr::Retro => "A RETRO".into(),
            Tr::Augment => "A x2".into(),
            Tr::Diminish => "A /2".into(),
            Tr::Sequence(k) => format!("A SEQ {k:+}"),
            Tr::Ornament => "A ORN".into(),
        }
    }
}

/// The motif developments, as pure functions of the motif (so each can be checked exactly). `span` is the motif's length in ticks.
pub fn transform(m: &[MN], tr: Tr, span: u32) -> Vec<MN> {
    let mut out: Vec<MN> = match tr {
        Tr::Orig => m.to_vec(),
        Tr::Transpose(k) | Tr::Sequence(k) => m.iter().map(|n| MN { step: n.step + k, ..*n }).collect(),
        Tr::Invert => m.iter().map(|n| MN { step: -n.step, ..*n }).collect(),
        Tr::Retro => m.iter().map(|n| MN { off: span.saturating_sub(n.off + n.dur), ..*n }).collect(),
        Tr::Augment => m.iter().map(|n| MN { off: n.off * 2, dur: n.dur * 2, step: n.step }).collect(),
        Tr::Diminish => m.iter().map(|n| MN { off: n.off / 2, dur: (n.dur / 2).max(1), step: n.step }).collect(),
        Tr::Ornament => {
            let mut v = Vec::new();
            for n in m {
                if n.dur >= 8 {
                    let a = n.dur / 2;
                    let b = n.dur / 4;
                    v.push(MN { off: n.off, dur: a, step: n.step });
                    v.push(MN { off: n.off + a, dur: b, step: n.step + 1 });
                    v.push(MN { off: n.off + a + b, dur: n.dur - a - b, step: n.step });
                } else {
                    v.push(*n);
                }
            }
            v
        }
    };
    out.sort_by_key(|n| n.off);
    out
}

/// How the pattern was made: what the LAB view shows.
#[derive(Clone, Debug, Default)]
pub struct GenInfo {
    pub engine: usize,
    pub chords: Vec<Chord>,
    pub tension: Vec<f32>,
    /// Euclidean rhythm per bar: hits, steps, turn.
    pub euclid: Vec<(u32, u32, u32)>,
    /// Automaton rows (one per bar) or the first Life generation (eight rows).
    pub ca: Vec<Vec<bool>>,
    pub ca_rule: usize,
    pub markov: Option<Markov>,
    /// (from, to) degree pairs the lead walked.
    pub markov_path: Vec<(u8, u8)>,
    pub motif: Vec<MotifRow>,
    pub poly: Vec<u32>,
    /// The chance of an onset on each step of a bar (the density field).
    pub field: Vec<f32>,
    pub grammar: String,
    pub grammar_name: String,
    pub kicks: Vec<u32>,
    pub score: f32,
}

#[derive(Clone, Debug, Default)]
pub struct MotifRow {
    pub bar: usize,
    pub label: String,
    pub notes: Vec<MN>,
    pub repeat_of: Option<usize>,
}

const CLASS_W: [f32; 6] = [1.0, 0.85, 0.65, 0.42, 0.22, 0.14];

pub fn tension(shape: usize, b: u32, bars: u32) -> f32 {
    let u = (b as f32 + 0.5) / bars.max(1) as f32;
    match shape {
        0 => 0.5,
        1 => u,
        2 => 1.0 - u,
        3 => (std::f32::consts::PI * u).sin(),
        4 => 0.5 + 0.5 * (std::f32::consts::TAU * u * (bars as f32 / 4.0).max(1.0)).sin(),
        _ => u * u * u,
    }
}

pub fn mono_lanes(s: &Spec) -> [bool; LANES] {
    [s.v[P_LEAD] != 6, true, false, false]
}

struct Ctx<'a> {
    s: &'a Spec,
    g: Grid,
    e: Eff,
    mel: Ladder,
    cl: Ladder,
    chords: Vec<Chord>,
    span: u32,
    tens: Vec<f32>,
    lo_i: i32,
    hi_i: i32,
}

impl<'a> Ctx<'a> {
    fn new(s: &'a Spec, hrng: &mut Rng) -> Ctx<'a> {
        let g = s.grid();
        let e = Eff::of(s);
        let (scale, root) = (s.v[P_SCALE] as usize, s.v[P_ROOT]);
        let mel = Ladder::new(scale, root);
        let cl = Ladder::new(chord_scale(scale), root);
        let mut span = match s.v[P_HARM] {
            0 => g.bar * 2,
            1 => g.bar,
            _ => g.bar / 2,
        };
        if g.bars == 1 && g.len < g.full_bar {
            span = g.len;
        }
        span = span.clamp(1, g.len);
        let n = g.len.div_ceil(span) as usize;
        let chords = progression(s.v[P_PROG] as usize, n, span, hrng, e.surp * 0.5);
        let tens = (0..g.bars).map(|b| tension(s.v[P_TENS] as usize, b, g.bars)).collect();
        let lo = (s.v[P_OCT] + 1) * 12;
        let lo_i = mel.near(lo) as i32;
        let hi_i = (mel.near(lo + s.v[P_RANGE] * 12) as i32).max(lo_i + 1);
        Ctx { s, g, e, mel, cl, chords, span, tens, lo_i, hi_i }
    }
    fn chord_at(&self, t: u32) -> Chord {
        self.chords[((t / self.span.max(1)) as usize).min(self.chords.len() - 1)]
    }
    fn ten_at(&self, t: u32) -> f32 {
        self.tens[self.g.bar_of(t) as usize]
    }
    fn vel(&self, rng: &mut Rng, class: u8, ten: f32, bonus: i32) -> i32 {
        let acc = [22, 12, 6, 0, -8, -14][class as usize % 6];
        let base = self.e.dynv + acc + ((ten - 0.5) * 24.0) as i32 + bonus;
        (base + (rng.sym() * self.e.human * 8.0) as i32).clamp(1, 127)
    }
    fn fold(&self, idx: i32) -> i32 {
        let n = self.mel.per_octave().max(1) as i32;
        let mut i = idx;
        for _ in 0..8 {
            if i > self.hi_i {
                i -= n;
            } else if i < self.lo_i {
                i += n;
            } else {
                break;
            }
        }
        i.clamp(self.lo_i, self.hi_i)
    }
    fn mid_i(&self) -> i32 {
        (self.lo_i + self.hi_i) / 2
    }
    fn tone_pcs(&self, c: &Chord) -> Vec<i32> {
        let t = chord_tones(&self.cl, c, 60);
        let n = if c.seventh { 4 } else { 3 };
        t[..n].iter().map(|m| m.rem_euclid(12)).collect()
    }
    fn is_tone(&self, midi: i32, c: &Chord) -> bool {
        self.tone_pcs(c).contains(&midi.rem_euclid(12))
    }
    /// The ladder index of the chord tone nearest to `idx` (within a few steps; else `idx`).
    fn tone_near(&self, idx: i32, c: &Chord) -> i32 {
        let mut best = idx;
        let mut bd = i32::MAX;
        for k in -3..=3 {
            let j = idx + k;
            if j < self.lo_i || j > self.hi_i {
                continue;
            }
            if self.is_tone(self.mel.at(j), c) && k.abs() < bd {
                bd = k.abs();
                best = j;
            }
        }
        best
    }
    fn root_idx(&self, t: u32) -> i32 {
        let c = self.chord_at(t);
        self.mel.near(chord_tones(&self.cl, &c, 60)[0]) as i32
    }
    fn is_fill_bar(&self, b: u32) -> bool {
        self.s.v[P_FILL] != 0 && self.g.bars >= 2 && ((b + 1) % 4 == 0 || b + 1 == self.g.bars)
    }
    fn dur(&self, rng: &mut Rng, t: u32, next: u32) -> u32 {
        let gap = next.saturating_sub(t).max(1);
        let mut f = 0.25 + 0.75 * self.e.gate;
        if rng.chance(0.12) {
            f *= 0.45;
        }
        ((gap as f32 * f).round() as u32).clamp(1, gap)
    }
    /// The onsets of bar `b` from the density field: (tick, class).
    fn density_onsets(&self, rng: &mut Rng, b: u32) -> Vec<(u32, u8)> {
        let ten = self.tens[b as usize];
        let scale = 0.15 + 1.75 * self.e.dens * (0.7 + 0.6 * ten);
        let mut out = Vec::new();
        for i in 0..self.g.spb {
            let t = b * self.g.bar + i * self.g.step;
            let class = self.g.class_of(t);
            let sync = 1.0 + self.e.surp * 0.6 * if class >= 3 { 1.0 } else { -0.3 };
            let p = (CLASS_W[class as usize] * scale * sync).clamp(0.0, 1.0);
            let anchor = i == 0 && rng.chance(0.9);
            if anchor || rng.chance(p) {
                out.push((t, class));
            }
        }
        if out.is_empty() {
            out.push((b * self.g.bar, 0));
        }
        out
    }
    fn field(&self) -> Vec<f32> {
        let ten = 0.5;
        let scale = 0.15 + 1.75 * self.e.dens * (0.7 + 0.6 * ten);
        (0..self.g.spb)
            .map(|i| {
                let class = self.g.class_of(i * self.g.step);
                let sync = 1.0 + self.e.surp * 0.6 * if class >= 3 { 1.0 } else { -0.3 };
                (CLASS_W[class as usize] * scale * sync).clamp(0.0, 1.0)
            })
            .collect()
    }
    fn ghost_prob(&self, rng: &mut Rng, class: u8) -> u8 {
        if class >= 4 {
            (55.0 + rng.f() * 35.0) as u8
        } else {
            100
        }
    }
    /// Repeats bars with the REPEAT setting's chance, moved by the chord change; fills the last bar of a phrase.
    fn per_bar(&self, rng: &mut Rng, transposable: bool, fillable: bool, mut f: impl FnMut(u32, &mut Rng, bool) -> Vec<Note>) -> Vec<Note> {
        let mut bars: Vec<Vec<Note>> = Vec::new();
        let mut out = Vec::new();
        for b in 0..self.g.bars {
            let fill = fillable && self.is_fill_bar(b);
            let rep = b > 0 && !fill && rng.chance(self.e.rep);
            let notes = if rep {
                let src = if rng.chance(0.5) { 0 } else { b - 1 };
                let delta = if transposable { self.root_idx(b * self.g.bar) - self.root_idx(src * self.g.bar) } else { 0 };
                bars[src as usize]
                    .iter()
                    .map(|n| {
                        let mut m = *n;
                        m.t += (b - src) * self.g.bar;
                        if delta != 0 {
                            let mut p = self.mel.step(n.p as i32, delta);
                            while p > self.mel.at(self.hi_i) + 12 {
                                p -= 12;
                            }
                            m.p = p.clamp(0, 127) as u8;
                        }
                        m
                    })
                    .collect()
            } else {
                f(b, rng, fill)
            };
            bars.push(notes.clone());
            out.extend(notes);
        }
        out
    }

    // ---------------------------------------------------------------- lead

    fn lead(&self, seed: u64, info: &mut GenInfo, prev: &Pattern, taught: &[u8]) -> Vec<Note> {
        let mut rng = Rng::new(seed);
        let engine = self.s.v[P_LEAD] as usize;
        info.engine = engine;
        info.field = self.field();
        let mut notes = match engine {
            0 => self.lead_motif(&mut rng, info),
            6 => self.lead_poly(&mut rng, info),
            7 => self.lead_one_note(&mut rng, info),
            _ => self.lead_stepper(engine, &mut rng, info, prev, taught),
        };
        // a lead that is not the polyrhythm one is one voice: a ratchet splits notes in place
        if engine != 6 && engine != 7 {
            ratchets(&mut notes, &mut rng, self.e.ratch * 0.35, 12);
        }
        notes
    }

    fn lead_fill(&self, rng: &mut Rng, b: u32, prev_idx: i32) -> Vec<Note> {
        let bs = b * self.g.bar;
        let c = self.chord_at(bs);
        let half = ((self.g.bar / 2) / self.g.step).max(1) * self.g.step;
        let mut out = Vec::new();
        let ten = self.tens[b as usize];
        // a held chord tone, then a run in the last half bar
        if self.g.bar > self.g.step * 2 {
            let i = self.tone_near(prev_idx, &c);
            out.push(Note::new(0, bs, half.saturating_sub(self.g.step).max(1), self.mel.at(i), self.vel(rng, 0, ten, 4)));
        }
        let start = bs + half.min(self.g.bar - self.g.step.min(self.g.bar));
        let n = ((bs + self.g.bar - start) / self.g.step).max(1);
        let up = rng.chance(0.5);
        let from = if up { self.lo_i + (self.hi_i - self.lo_i) / 3 } else { self.hi_i - (self.hi_i - self.lo_i) / 3 };
        for i in 0..n {
            let idx = self.fold(from + if up { i as i32 } else { -(i as i32) });
            let v = 55 + (60 * i / n.max(1)) as i32;
            out.push(Note::new(0, start + i * self.g.step, (self.g.step as f32 * (0.4 + 0.5 * self.e.gate)).max(1.0) as u32, self.mel.at(idx), v));
        }
        out
    }

    fn lead_stepper(&self, engine: usize, rng: &mut Rng, info: &mut GenInfo, prev: &Pattern, taught: &[u8]) -> Vec<Note> {
        let g = self.g;
        let n_deg = self.mel.per_octave().clamp(1, 12);
        let root = self.s.v[P_ROOT];
        let deg_of = |m: i32| -> u8 {
            let iv = crate::app::music_scales::intervals(self.s.v[P_SCALE] as usize);
            let pc = (m - root).rem_euclid(12);
            iv.iter().position(|x| *x == pc).unwrap_or(0) as u8
        };
        // Markov: train on the chosen text
        let mut chain = Markov::new(n_deg);
        if engine == 2 {
            let from_pat: Vec<u8> = prev.notes.iter().filter(|n| n.lane == 0).map(|n| deg_of(n.p as i32)).collect();
            let from_taught: Vec<u8> = taught.iter().map(|m| deg_of(*m as i32)).collect();
            let corpus: Vec<u8> = match self.s.v[P_MARK] {
                1 if from_taught.len() >= 3 => from_taught,
                2 if from_pat.len() >= 3 => from_pat,
                _ => CORPORA[self.s.v[P_STYLE] as usize % 12].to_vec(),
            };
            chain.train(&corpus);
            info.markov = Some(chain.clone());
        }
        // automaton: all the generations, one per bar
        let rule = self.s.v[P_RULE] as usize;
        let life = rule >= RULES.len();
        let w = (g.spb as usize).clamp(1, 64);
        let mut ca_all: Vec<Vec<bool>> = Vec::new();
        let mut life_grid: Vec<bool> = Vec::new();
        if engine == 4 {
            if life {
                life_grid = (0..w * 8).map(|_| rng.chance(0.33)).collect();
                info.ca = (0..8).map(|y| life_grid[y * w..(y + 1) * w].to_vec()).collect();
            } else {
                let mut init = vec![false; w];
                if matches!(RULES[rule], 30 | 90 | 110 | 150) {
                    init[w / 2] = true;
                } else {
                    for c in init.iter_mut() {
                        *c = rng.chance(0.4);
                    }
                    if !init.iter().any(|c| *c) {
                        init[0] = true;
                    }
                }
                ca_all = ca_rows(RULES[rule], &init, g.bars as usize);
                info.ca = ca_all.clone();
            }
            info.ca_rule = rule;
        }
        // fractal: the grammar's text
        let mut gram: Vec<char> = Vec::new();
        if engine == 5 {
            let gi = (self.s.v[P_SEED] as usize + self.s.v[P_RULE] as usize) % GRAMMARS.len();
            let text = lsystem("A", GRAMMARS[gi].1, 7, 800);
            info.grammar_name = GRAMMARS[gi].0.to_string();
            info.grammar = text.chars().take(120).collect();
            gram = text.chars().collect();
        }
        let mut gpos = 0usize;
        let mut prev_idx = self.mid_i();
        let mut mk_state = 0usize;
        let mut life_grid_cur = life_grid;
        let root_c0 = self.chord_at(0);
        let _ = root_c0;
        let leap = self.e.leap;
        let shape = self.s.v[P_CONTOUR] as usize;
        let eu_rot = self.s.v[P_ROT] as u32;
        self.per_bar(rng, true, true, |b, rng, fill| {
            let bs = b * g.bar;
            let ten = self.tens[b as usize];
            if fill {
                let notes = self.lead_fill(rng, b, prev_idx);
                if let Some(l) = notes.last() {
                    prev_idx = self.mel.near(l.p as i32) as i32;
                }
                return notes;
            }
            // the onsets of this bar
            let ons: Vec<(u32, u8)> = match engine {
                3 => {
                    let n = g.spb;
                    let k = ((self.e.dens * n as f32 * 0.75).round() as u32).clamp(1, n);
                    let mut rot = eu_rot;
                    if rng.chance(self.e.surp * 0.6) {
                        rot += rng.below(n);
                    }
                    let pat = euclid(k, n, rot);
                    info.euclid.push((k, n, rot % n.max(1)));
                    pat.iter().enumerate().filter(|(_, h)| **h).map(|(i, _)| (bs + i as u32 * g.step, g.class_of(bs + i as u32 * g.step))).collect()
                }
                4 => {
                    let mut v = Vec::new();
                    if life {
                        for x in 0..w {
                            if (0..8).any(|y| life_grid_cur[y * w + x]) {
                                v.push(x);
                            }
                        }
                    } else {
                        let row = &ca_all[(b as usize).min(ca_all.len() - 1)];
                        for (x, c) in row.iter().enumerate() {
                            if *c {
                                v.push(x);
                            }
                        }
                    }
                    v.into_iter().filter(|x| (*x as u32) < g.spb).map(|x| (bs + x as u32 * g.step, g.class_of(bs + x as u32 * g.step))).collect()
                }
                5 => {
                    let mut v = Vec::new();
                    for i in 0..g.spb {
                        let sym = gram.get(gpos % gram.len().max(1)).copied().unwrap_or('R');
                        gpos += 1;
                        let t = bs + i * g.step;
                        let class = g.class_of(t);
                        let thin = (1.0 - self.e.dens) * 0.6;
                        if sym != 'S' && (class <= 1 || !rng.chance(thin)) {
                            v.push((t, class));
                        }
                    }
                    v
                }
                _ => self.density_onsets(rng, b),
            };
            let ons = if ons.is_empty() { vec![(bs, 0u8)] } else { ons };
            let mut out = Vec::with_capacity(ons.len());
            for (j, &(t, class)) in ons.iter().enumerate() {
                let c = self.chord_at(t);
                let strong = class <= 2;
                let idx = match engine {
                    1 => {
                        let v = (t - bs) as f32 / g.bar.max(1) as f32;
                        let u = (t as f32) / g.len.max(1) as f32;
                        let sh = match shape {
                            0 => (std::f32::consts::PI * u).sin(),
                            1 => 0.5 + 0.5 * (std::f32::consts::TAU * u * (g.bars as f32 / 2.0).max(1.0)).sin(),
                            2 => u,
                            3 => 1.0 - u,
                            4 => v,
                            _ => 0.5,
                        };
                        let target = self.lo_i as f32 + (0.15 + 0.7 * (sh + (ten - 0.5) * 0.3).clamp(0.0, 1.0)) * (self.hi_i - self.lo_i) as f32;
                        self.pick_near(rng, prev_idx, target, strong, &c, shape == 5, leap)
                    }
                    2 => {
                        let mut bias = [1.0f32; 12];
                        if strong {
                            for d in 0..n_deg {
                                let iv = crate::app::music_scales::intervals(self.s.v[P_SCALE] as usize);
                                let pc = (root + iv[d % iv.len()]).rem_euclid(12);
                                if self.tone_pcs(&c).contains(&pc) {
                                    bias[d] = 3.0;
                                }
                            }
                        }
                        let cur = deg_of(self.mel.at(prev_idx));
                        let nxt = chain.next(rng, mk_state, 0.03 + self.e.surp * 0.5, &bias);
                        info.markov_path.push((cur, nxt as u8));
                        mk_state = nxt;
                        // the note of that degree nearest the last one, inside the range
                        let mut best = prev_idx;
                        let mut bd = i32::MAX;
                        for i in self.lo_i..=self.hi_i {
                            if deg_of(self.mel.at(i)) as usize == nxt && (i - prev_idx).abs() < bd {
                                bd = (i - prev_idx).abs();
                                best = i;
                            }
                        }
                        best
                    }
                    3 => {
                        // arpeggiate the chord up and down through the range
                        let tones = chord_tones(&self.cl, &c, self.mel.at(self.lo_i));
                        let mut ladder: Vec<i32> = Vec::new();
                        for oct in 0..=(self.s.v[P_RANGE]) {
                            for k in 0..3 {
                                ladder.push(tones[k] + 12 * oct);
                            }
                        }
                        let hi_m = self.mel.at(self.hi_i);
                        let lo_m = self.mel.at(self.lo_i);
                        ladder.retain(|m| *m >= lo_m && *m <= hi_m);
                        if ladder.is_empty() {
                            ladder.push(tones[0]);
                        }
                        let n = ladder.len();
                        let cyc = (j + b as usize) % (2 * n.max(2) - 2).max(1);
                        let at = if cyc < n { cyc } else { 2 * n - 2 - cyc };
                        let mut i = self.mel.near(ladder[at.min(n - 1)]) as i32;
                        if rng.chance(self.e.surp * 0.25) {
                            i = self.fold(i + if rng.chance(0.5) { 1 } else { -1 });
                        }
                        i
                    }
                    4 => {
                        if life {
                            let col = ((t - bs) / g.step) as usize;
                            let y = (0..8).find(|y| life_grid_cur[y * w + col.min(w - 1)]).unwrap_or(0) as i32;
                            let i = self.lo_i + (7 - y) * (self.hi_i - self.lo_i) / 7;
                            if strong && rng.chance(0.5) {
                                self.tone_near(i, &c)
                            } else {
                                i
                            }
                        } else {
                            let row = &ca_all[(b as usize).min(ca_all.len() - 1)];
                            let x = ((t - bs) / g.step) as usize % row.len().max(1);
                            let l = row[(x + row.len() - 1) % row.len()] as i32;
                            let r = row[(x + 1) % row.len()] as i32;
                            let v = 1 + l * 2 + r + (b as i32 % 2) * 2;
                            let i = self.lo_i + v * (self.hi_i - self.lo_i) / 7;
                            if strong && rng.chance(0.5) {
                                self.tone_near(i.min(self.hi_i), &c)
                            } else {
                                i.min(self.hi_i)
                            }
                        }
                    }
                    _ => {
                        let sym = gram.get(gpos.wrapping_sub(1) % gram.len().max(1)).copied().unwrap_or('R');
                        let step = match sym {
                            'U' => 1,
                            'D' => -1,
                            'L' => leap.min(3),
                            'J' => -leap.min(3),
                            _ => 0,
                        };
                        let mut i = prev_idx + step;
                        if i > self.hi_i || i < self.lo_i {
                            i = self.fold(i);
                        }
                        if strong && !self.is_tone(self.mel.at(i), &c) && rng.chance(0.5) {
                            i = self.tone_near(i, &c);
                        }
                        i
                    }
                };
                let idx = idx.clamp(self.lo_i, self.hi_i);
                prev_idx = idx;
                let next_t = ons.get(j + 1).map(|o| o.0).unwrap_or(bs + g.bar);
                let mut n = Note::new(0, t, self.dur(rng, t, next_t), self.mel.at(idx), self.vel(rng, class, ten, if j == 0 { 6 } else { 0 }));
                n.prob = self.ghost_prob(rng, class);
                out.push(n);
            }
            if engine == 4 && life {
                life_grid_cur = life_step(&life_grid_cur, w, 8);
            }
            out
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn pick_near(&self, rng: &mut Rng, prev: i32, target: f32, strong: bool, c: &Chord, walk: bool, leap: i32) -> i32 {
        let mut best = prev;
        let mut bs = f32::MIN;
        for k in -leap..=leap {
            let idx = prev + k;
            if idx < self.lo_i || idx > self.hi_i {
                continue;
            }
            let m = self.mel.at(idx);
            let mut sc = if walk { -(k.abs() as f32) * 0.35 } else { -(idx as f32 - target).abs() };
            if strong && self.is_tone(m, c) {
                sc += 2.5;
            }
            if k == 0 {
                sc -= 1.2;
            }
            sc += rng.f() * (0.5 + 4.0 * self.e.surp);
            if sc > bs {
                bs = sc;
                best = idx;
            }
        }
        best
    }

    fn make_motif(&self, rng: &mut Rng, span: u32) -> Vec<MN> {
        let g = self.g;
        let n_steps = (span / g.step).max(1);
        let want = ((1.0 + self.e.dens * 3.4).round() as u32).clamp(1, 4).min(n_steps);
        let mut at: Vec<u32> = vec![0];
        let mut guard = 0;
        while (at.len() as u32) < want && guard < 50 {
            guard += 1;
            let s = 1 + rng.below(n_steps.saturating_sub(1).max(1));
            let strong = g.class_of(s * g.step) <= 2;
            if s < n_steps && !at.contains(&s) && (strong || rng.chance(0.55)) {
                at.push(s);
            }
        }
        at.sort_unstable();
        let mut step = 0i32;
        let mut out = Vec::new();
        for (i, s) in at.iter().enumerate() {
            let off = s * g.step;
            let end = at.get(i + 1).map(|n| n * g.step).unwrap_or(span);
            let dur = (((end - off) as f32) * (0.5 + 0.5 * self.e.gate)).max(1.0) as u32;
            if i > 0 {
                let leapy = rng.chance(0.15 + 0.3 * self.e.surp);
                step += *[-2, -1, -1, 1, 1, 2].get(rng.below(6) as usize).unwrap_or(&1) * if leapy { 2 } else { 1 };
            }
            out.push(MN { off, dur: dur.min(span - off).max(1), step });
        }
        if let Some(l) = out.last_mut() {
            // end the figure on a chord-tone-like step (a third or a fifth over the root, or home)
            if want > 1 {
                l.step = [0, 2, 4, -3][rng.below(4) as usize];
            }
        }
        out
    }

    fn phrase_plan(&self, rng: &mut Rng) -> Vec<(Tr, Tr, bool)> {
        let n = self.g.bars as usize;
        let mut scheme = self.s.v[P_PHRASE] as usize;
        if scheme == 0 {
            scheme = match n {
                1 => 5,
                2..=3 => 1,
                4..=7 => *[1, 2, 3].get(rng.below(3) as usize).unwrap_or(&1),
                _ => *[4, 1, 3].get(rng.below(3) as usize).unwrap_or(&4),
            };
        }
        (0..n)
            .map(|b| {
                let bi = b as i32;
                match scheme {
                    1 => {
                        if b % 2 == 0 {
                            (Tr::Orig, Tr::Sequence(1), false)
                        } else {
                            (Tr::Invert, Tr::Retro, false)
                        }
                    }
                    2 => (Tr::Sequence(bi % 4), Tr::Sequence(bi % 4 + 1), false),
                    3 => {
                        let up = if b * 2 < n { bi } else { n as i32 - 1 - bi };
                        (Tr::Sequence(up), Tr::Sequence(up + 1), false)
                    }
                    4 => match b % 4 {
                        0 | 1 => (Tr::Orig, Tr::Sequence(1), false),
                        2 => (Tr::Transpose(2), Tr::Invert, true),
                        _ => (Tr::Orig, Tr::Ornament, false),
                    },
                    _ => (Tr::Orig, Tr::Orig, false),
                }
            })
            .collect()
    }

    fn lead_motif(&self, rng: &mut Rng, info: &mut GenInfo) -> Vec<Note> {
        let g = self.g;
        let span = if g.bar >= g.step * 2 { ((g.bar / 2) / g.step).max(1) * g.step } else { g.bar };
        let ma = self.make_motif(rng, span);
        let mb = self.make_motif(rng, span);
        let plan = self.phrase_plan(rng);
        let mut prev_idx = self.mid_i();
        let mut rows: Vec<MotifRow> = Vec::new();
        let rep_before = rng.0;
        let _ = rep_before;
        let notes = self.per_bar(rng, true, true, |b, rng, fill| {
            let bs = b * g.bar;
            if fill {
                let v = self.lead_fill(rng, b, prev_idx);
                if let Some(l) = v.last() {
                    prev_idx = self.mel.near(l.p as i32) as i32;
                }
                rows.push(MotifRow { bar: b as usize, label: "FILL".into(), notes: vec![], repeat_of: None });
                return v;
            }
            let (t1, t2, use_b) = plan[b as usize];
            let base = if use_b { &mb } else { &ma };
            let c = self.chord_at(bs);
            let tones = chord_tones(&self.cl, &c, self.mel.at(self.mid_i()));
            let anchor = self.mel.near(tones[0]) as i32;
            let ten = self.tens[b as usize];
            let mut out = Vec::new();
            let mut row = MotifRow { bar: b as usize, label: format!("{}{}", if use_b { "B " } else { "" }, t1.label()), notes: transform(base, t1, span), repeat_of: None };
            for (k, tr) in [t1, t2].iter().enumerate() {
                let t0 = bs + k as u32 * span;
                if t0 >= bs + g.bar || (k == 1 && span * 2 > g.bar) {
                    break;
                }
                let figure = transform(base, *tr, span);
                for (i, m) in figure.iter().enumerate() {
                    let t = t0 + m.off;
                    if t >= bs + g.bar {
                        continue;
                    }
                    let class = g.class_of(t);
                    let mut idx = self.fold(anchor + m.step);
                    if class <= 2 && m.dur >= g.step * 2 && !self.is_tone(self.mel.at(idx), &c) && rng.chance(0.7) {
                        idx = self.tone_near(idx, &c);
                    }
                    prev_idx = idx;
                    let d = m.dur.min(bs + g.bar - t).max(1);
                    let mut n = Note::new(0, t, d, self.mel.at(idx), self.vel(rng, class, ten, if i == 0 && k == 0 { 8 } else { 0 }));
                    n.prob = self.ghost_prob(rng, class);
                    out.push(n);
                }
                if k == 1 {
                    row.label = format!("{} + {}", row.label, tr.label());
                }
            }
            rows.push(row);
            out
        });
        // a phrase ends at rest on a chord tone
        let mut notes = notes;
        if let Some(last) = notes.iter_mut().max_by_key(|n| n.t) {
            let c = self.chord_at(last.t);
            let i = self.mel.near(last.p as i32) as i32;
            last.p = self.mel.at(self.tone_near(i, &c)).clamp(0, 127) as u8;
        }
        info.motif = rows;
        notes
    }

    fn lead_poly(&self, rng: &mut Rng, info: &mut GenInfo) -> Vec<Note> {
        let g = self.g;
        let set = POLYS[self.s.v[P_POLY] as usize % POLYS.len()];
        info.poly = set.to_vec();
        let mut out = Vec::new();
        for b in 0..g.bars {
            let bs = b * g.bar;
            let c = self.chord_at(bs);
            let tones = chord_tones(&self.cl, &c, self.mel.at(self.lo_i));
            let ten = self.tens[b as usize];
            for (j, &n) in set.iter().enumerate() {
                let n = n.min(g.bar).max(1);
                let mut p = self.mel.snap(tones[j % 4] + 12 * (j as i32 / 4));
                // keep every layer on its own pitch so no layer overlaps another
                while out.iter().any(|x: &Note| x.p as i32 == p && x.t == bs) {
                    p += 12;
                }
                while p > self.mel.at(self.hi_i) + 4 {
                    p -= 12;
                }
                for i in 0..n {
                    let t = bs + ((i as u64 * g.bar as u64 + n as u64 / 2) / n as u64) as u32;
                    let t = if i == 0 { bs } else { t };
                    let gap = g.bar / n;
                    let d = ((gap as f32) * (0.3 + 0.5 * self.e.gate)).max(1.0) as u32;
                    let class = g.class_of(t);
                    let mut note = Note::new(0, t, d, p, self.vel(rng, class, ten, -6 * j as i32));
                    if i != 0 && rng.chance(self.e.surp * 0.3) {
                        note.prob = 60;
                    }
                    out.push(note);
                }
            }
        }
        out
    }

    /// A rhythm score: higher is a better single-note rhythm for the bar (a heuristic; see the doc).
    fn rhythm_score(&self, ons: &[u32], rng: &mut Rng) -> f32 {
        let g = self.g;
        if ons.is_empty() {
            return -100.0;
        }
        let mut sorted = ons.to_vec();
        sorted.sort_unstable();
        let n = sorted.len() as f32;
        let target = (self.e.dens * g.spb as f32 * 0.6).max(1.0);
        let mut s = -(n - target).abs() * 1.2;
        if sorted[0] % g.bar == 0 {
            s += 2.0;
        }
        let off = sorted.iter().filter(|t| g.class_of(**t) >= 3).count() as f32 / n;
        s += 1.5 - (off - 0.35).abs() * 4.0;
        let mut gaps: Vec<u32> = sorted.windows(2).map(|w| w[1] - w[0]).collect();
        gaps.push(g.bar - sorted[sorted.len() - 1] % g.bar + sorted[0] % g.bar);
        let maxgap = *gaps.iter().max().unwrap_or(&0) as f32 / g.bar.max(1) as f32;
        if ons.len() >= 2 && maxgap > 0.5 {
            s -= (maxgap - 0.5) * 8.0;
        }
        let mut distinct = gaps.clone();
        distinct.sort_unstable();
        distinct.dedup();
        s += 0.7 * (distinct.len().min(3) as f32) - if distinct.len() > 4 { 1.0 } else { 0.0 };
        let groups_n = groups(g.meter);
        let covered = groups_n.iter().enumerate().filter(|(i, st)| {
            let end = groups_n.get(i + 1).copied().unwrap_or(g.full_bar);
            sorted.iter().any(|t| t % g.bar.max(1) >= **st && t % g.bar.max(1) < end)
        });
        s += 2.0 * covered.count() as f32 / groups_n.len().max(1) as f32;
        s + rng.f() * 0.05
    }

    fn lead_one_note(&self, rng: &mut Rng, info: &mut GenInfo) -> Vec<Note> {
        let g = self.g;
        let lo = self.mel.at(self.lo_i);
        // the key's root in the lower middle of the range
        let target = lo + 5;
        let rp = self.s.v[P_ROOT];
        let mut pitch = target - (target - rp).rem_euclid(12);
        if target - pitch > 6 {
            pitch += 12;
        }
        let mut best_all = f32::MIN;
        let mut bars: Vec<Vec<Note>> = Vec::new();
        let mut out = Vec::new();
        for b in 0..g.bars {
            let bs = b * g.bar;
            if b > 0 && rng.chance(self.e.rep) {
                let src = if rng.chance(0.5) { 0 } else { b as usize - 1 };
                let v: Vec<Note> = bars[src].iter().map(|n| Note { t: n.t + (b - src as u32) * g.bar, ..*n }).collect();
                out.extend(v.iter().copied());
                bars.push(v);
                continue;
            }
            if self.is_fill_bar(b) {
                // the fill bar rolls on the one note
                let mut v = Vec::new();
                let n = g.spb.min(8).max(1);
                let start = bs + g.bar - n * g.step;
                for i in 0..n {
                    v.push(Note::new(0, start + i * g.step, (g.step as f32 * 0.7).max(1.0) as u32, pitch, 50 + (65 * i / n) as i32));
                }
                out.extend(v.iter().copied());
                bars.push(v);
                continue;
            }
            // candidates: three ways of making a rhythm, many of each, the best one by score
            let mut best: Option<(f32, Vec<u32>)> = None;
            for cand in 0..48 {
                let ons: Vec<u32> = match cand % 3 {
                    0 => self.density_onsets(rng, b).into_iter().map(|o| o.0).collect(),
                    1 => {
                        let k = ((self.e.dens * g.spb as f32 * 0.6).round() as u32).clamp(1, g.spb);
                        let rot = rng.below(g.spb);
                        euclid(k, g.spb, rot).iter().enumerate().filter(|(_, h)| **h).map(|(i, _)| bs + i as u32 * g.step).collect()
                    }
                    _ => {
                        let init: Vec<bool> = (0..g.spb.clamp(1, 64)).map(|_| rng.chance(0.35)).collect();
                        let rows = ca_rows(RULES[rng.below(3) as usize], &init, 2);
                        let mut v: Vec<u32> = rows[1].iter().enumerate().filter(|(_, c)| **c).map(|(i, _)| bs + i as u32 * g.step).collect();
                        if v.is_empty() {
                            v.push(bs);
                        }
                        v
                    }
                };
                let sc = self.rhythm_score(&ons, rng);
                if best.as_ref().is_none_or(|b| sc > b.0) {
                    best = Some((sc, ons));
                }
            }
            let (sc, mut ons) = best.unwrap_or((0.0, vec![bs]));
            best_all = best_all.max(sc);
            ons.sort_unstable();
            ons.dedup();
            let ten = self.tens[b as usize];
            let mut v = Vec::new();
            for (j, t) in ons.iter().enumerate() {
                let class = g.class_of(*t);
                let next = ons.get(j + 1).copied().unwrap_or(bs + g.bar);
                // accent on strong places, ghosts on the weak ones: the whole expression is in the velocity
                let vel = match class {
                    0 => 118,
                    1 | 2 => 98,
                    3 => 78,
                    _ => 46,
                };
                let mut n = Note::new(0, *t, self.dur(rng, *t, next), pitch, (vel + ((ten - 0.5) * 12.0) as i32 + (rng.sym() * self.e.human * 8.0) as i32 + (self.e.dynv - 82) / 2).clamp(1, 127));
                n.prob = self.ghost_prob(rng, class);
                v.push(n);
            }
            out.extend(v.iter().copied());
            bars.push(v);
        }
        info.score = best_all;
        ratchets(&mut out, rng, self.e.ratch * 0.6, 12);
        out
    }

    // ---------------------------------------------------------------- drums

    fn drums(&self, seed: u64, info: &mut GenInfo) -> Vec<Note> {
        let mut rng = Rng::new(seed);
        let kit = KITS[self.s.v[P_KIT] as usize % KITS.len()];
        let g = self.g;
        let mut notes = self.per_bar(&mut rng, false, true, |b, rng, fill| self.drum_bar(&kit, b, rng, fill));
        let hat_p = self.e.ratch * 0.5;
        // ratchets on the hats: rolls
        let mut hats: Vec<Note> = notes.iter().filter(|n| n.p == HAT).copied().collect();
        notes.retain(|n| n.p != HAT);
        ratchets(&mut hats, &mut rng, hat_p, 6);
        notes.extend(hats);
        info.kicks = notes.iter().filter(|n| n.p == KICK).map(|n| n.t).collect();
        let _ = g;
        notes
    }

    fn drum_bar(&self, kit: &Kit, b: u32, rng: &mut Rng, fill: bool) -> Vec<Note> {
        let g = self.g;
        let bs = b * g.bar;
        let ten = self.tens[b as usize];
        let mut out: Vec<Note> = Vec::new();
        let step24 = g.step % 24 == 0;
        let keep = |t: u32| !step24 || t % g.step == 0;
        let templ = g.meter == 0 && g.bar == 384 && !kit.k.is_empty();
        let mut open_at: Vec<u32> = Vec::new();
        let dyn_k = self.e.dynv - 82;
        let v = |x: i32| (x + dyn_k).clamp(1, 127);
        if templ {
            for (name, pitch, loud) in [(kit.k, KICK, 112), (kit.s, if kit.name == "HOUSE" { CLAP } else { SNARE }, 104), (kit.o, OPEN, 74), (kit.p, RIM, 78)] {
                for (i, ch) in name.chars().enumerate() {
                    let t = bs + i as u32 * 24;
                    if !keep(t - bs) {
                        continue;
                    }
                    let (hit, vel) = match ch {
                        'x' => (true, loud),
                        'o' => (true, loud / 2),
                        _ => (false, 0),
                    };
                    if hit {
                        let d = match pitch {
                            OPEN => 48,
                            KICK => 24,
                            _ => 18,
                        };
                        let mut n = Note::new(3, t, d, pitch as i32, v(vel + if i % 4 == 0 { 6 } else { 0 }));
                        if ch == 'o' {
                            n.prob = 75;
                        }
                        if pitch == OPEN {
                            open_at.push(t);
                        }
                        out.push(n);
                    }
                }
            }
        }
        let gs = groups(g.meter);
        for i in 0..g.spb {
            let t = bs + i * g.step;
            let x = t - bs;
            let class = g.class_of(t) as usize;
            if !templ {
                if rng.chance(kit.kick[class]) {
                    out.push(Note::new(3, t, 24, KICK as i32, v(if class == 0 { 118 } else { 104 })));
                }
                let gi = gs.iter().position(|s| *s == x);
                let snare_rule = match (kit.rule, gi) {
                    (1, Some(i)) if i % 2 == 1 => true,
                    (2, Some(1)) => true,
                    _ => false,
                };
                if snare_rule || rng.chance(kit.snare[class]) {
                    out.push(Note::new(3, t, 24, SNARE as i32, v(102)));
                }
            }
            // hats follow the active grid whatever the kit's template says
            if !open_at.contains(&t) {
                let p = (kit.hat[class] * (0.35 + 1.3 * self.e.dens) * (0.8 + 0.4 * ten)).clamp(0.0, 1.0);
                if rng.chance(p) {
                    let vel = [88, 80, 78, 66, 50, 40][class];
                    let mut n = Note::new(3, t, 12, HAT as i32, v(vel) + if rng.chance(0.2) { -10 } else { 0 });
                    n.prob = if class >= 4 { 85 } else { 100 };
                    out.push(n);
                }
            }
            // surprise: ghost notes and extra pushes
            if rng.chance(kit.perc[class] * (0.3 + 1.4 * self.e.surp)) {
                let pitch = if rng.chance(0.3) { TOM_LO } else { RIM };
                let mut n = Note::new(3, t, 18, pitch as i32, v(70));
                n.prob = 80;
                out.push(n);
            }
            if class >= 4 && rng.chance(kit.ghost * self.e.surp * 0.18) {
                let mut n = Note::new(3, t, 12, SNARE as i32, v(40));
                n.prob = 70;
                out.push(n);
            }
            if class >= 3 && rng.chance(kit.ghost * self.e.surp * 0.1) {
                let mut n = Note::new(3, t, 18, KICK as i32, v(84));
                n.prob = 75;
                out.push(n);
            }
        }
        if fill && g.spb >= 4 {
            // the last beat group becomes a snare roll that grows, over one kick
            let last = *gs.last().unwrap_or(&0);
            let from = bs + last.min(g.bar.saturating_sub(g.step));
            out.retain(|n| n.t < from);
            let n = ((bs + g.bar - from) / g.step).max(1);
            out.push(Note::new(3, from, 24, KICK as i32, v(112)));
            for i in 0..n {
                out.push(Note::new(3, from + i * g.step, (g.step / 2).max(1), SNARE as i32, 48 + (70 * i / n) as i32));
            }
        }
        if self.s.v[P_FILL] != 0 && b > 0 && b % 4 == 0 {
            out.push(Note::new(3, bs, 192, 49, v(92)));
        }
        out
    }

    // ---------------------------------------------------------------- bass

    fn bass(&self, seed: u64, kicks: &[u32]) -> Vec<Note> {
        let mut rng = Rng::new(seed);
        let g = self.g;
        let kind = self.s.v[P_BASS] as usize;
        let bass_lo = 28;
        let place = |m: i32| -> i32 {
            let mut x = m;
            while x > bass_lo + 24 {
                x -= 12;
            }
            while x < bass_lo {
                x += 12;
            }
            x
        };
        self.per_bar(&mut rng, true, false, |b, rng, _| {
            let bs = b * g.bar;
            let ten = self.tens[b as usize];
            let c = self.chord_at(bs);
            let tones = chord_tones(&self.cl, &c, 40);
            let root = place(tones[0]);
            let fifth = place(tones[2]);
            let mut ons: Vec<(u32, u8)> = Vec::new();
            match kind {
                0..=2 | 4 => {
                    for k in kicks.iter().filter(|k| **k >= bs && **k < bs + g.bar) {
                        ons.push((*k, g.class_of(*k)));
                    }
                    if kind == 4 {
                        for i in 0..g.spb {
                            let t = bs + i * g.step;
                            let class = g.class_of(t);
                            if class >= 3 && !ons.iter().any(|o| o.0 == t) && rng.chance(0.12 + 0.35 * self.e.dens) {
                                ons.push((t, class));
                            }
                        }
                    }
                    if ons.is_empty() || (rng.chance(self.e.dens * 0.4) && kind != 4) {
                        let g0 = (bs, 0u8);
                        if !ons.iter().any(|o| o.0 == bs) {
                            ons.push(g0);
                        }
                    }
                }
                3 => {
                    for s in groups(g.meter) {
                        if s < g.bar {
                            ons.push((bs + s, g.class_of(bs + s)));
                        }
                    }
                }
                5 => {
                    let mut t = bs;
                    while t < bs + g.bar {
                        ons.push((t, g.class_of(t)));
                        t += self.span.max(1);
                    }
                    if self.span >= g.bar * 2 {
                        ons.truncate(1);
                    }
                }
                _ => {
                    for i in 0..g.spb {
                        let t = bs + i * g.step;
                        let class = g.class_of(t);
                        let p = (CLASS_W[class as usize] * (0.5 + 1.4 * self.e.dens)).clamp(0.0, 1.0);
                        if i == 0 || rng.chance(p) {
                            ons.push((t, class));
                        }
                    }
                }
            }
            ons.sort_unstable();
            ons.dedup_by_key(|o| o.0);
            let next_c = self.chord_at((bs + g.bar).min(g.len - 1));
            let mut out = Vec::new();
            for (j, &(t, class)) in ons.iter().enumerate() {
                let tc = self.chord_at(t);
                let (r, f5) = if tc == c { (root, fifth) } else {
                    let tt = chord_tones(&self.cl, &tc, 40);
                    (place(tt[0]), place(tt[2]))
                };
                let last = j + 1 == ons.len();
                let mut p = match kind {
                    1 => if j % 2 == 0 { r } else { r + 12 },
                    2 => if j % 2 == 0 { r } else { f5 },
                    3 => {
                        let seq = [r, place(tones[1]), f5, place(self.mel.step(r, 1))];
                        seq[j % 4]
                    }
                    4 => if class >= 3 { *[r, r + 12, f5].get(rng.below(3) as usize).unwrap_or(&r) } else { r },
                    6 => *[r, r, r, r + 12, f5, place(tones[1])].get(rng.below(6) as usize).unwrap_or(&r),
                    _ => r,
                };
                if last && next_c != tc && rng.chance(0.35 + 0.4 * self.e.surp) && kind != 5 {
                    let nr = place(chord_tones(&self.cl, &next_c, 40)[0]);
                    p = self.mel.step(nr, if rng.chance(0.5) { 1 } else { -1 });
                }
                let next_t = ons.get(j + 1).map(|o| o.0).unwrap_or(bs + g.bar);
                let mut d = self.dur(rng, t, next_t);
                if kind == 5 {
                    d = ((next_t - t) as f32 * 0.97) as u32;
                }
                if kind == 6 && rng.chance(0.35) {
                    d = next_t - t; // a slide: the note runs into the next one
                }
                let accent = if kind == 6 && rng.chance(0.3) { 14 } else { 0 };
                let ghost = kind == 4 && class >= 3;
                let mut n = Note::new(1, t, d, p, self.vel(rng, class, ten, accent - if ghost { 28 } else { 0 }));
                if ghost {
                    n.prob = 80;
                }
                out.push(n);
            }
            out
        })
    }

    // ---------------------------------------------------------------- chords

    fn chords_lane(&self, seed: u64) -> Vec<Note> {
        let mut rng = Rng::new(seed);
        let g = self.g;
        let comp = self.s.v[P_COMP] as usize;
        if comp == 0 {
            return Vec::new();
        }
        let mut prev: Vec<i32> = Vec::new();
        let mut out = Vec::new();
        let u = unit(g.meter);
        for c in self.chords.iter() {
            let ten = self.ten_at(c.t.min(g.len - 1));
            let n = if c.seventh || comp == 5 { 4 } else { 3 };
            let tones = chord_tones(&self.cl, c, 52);
            let voicing = voice(&prev, &tones[..n]);
            prev = voicing.clone();
            let end = (c.t + c.d).min(g.len);
            // the hits of this chord: (tick, length, loudness bonus)
            let mut hits: Vec<(u32, u32, i32)> = Vec::new();
            match comp {
                1 | 5 => hits.push((c.t, ((end - c.t) as f32 * 0.98) as u32, if comp == 5 { -14 } else { 0 })),
                2 | 3 | 4 => {
                    let mut b = c.t / g.bar.max(1);
                    while b * g.bar < end {
                        let bs = b * g.bar;
                        let ticks: Vec<u32> = match comp {
                            2 => groups(g.meter).iter().map(|s| bs + s).collect(),
                            3 => (0..g.bar / (u / 2).max(1)).map(|i| i * (u / 2).max(1)).filter(|x| x % u == u / 2).map(|x| bs + x).collect(),
                            _ => {
                                if g.meter == 0 && g.bar == 384 {
                                    vec![bs, bs + 144, bs + 288]
                                } else {
                                    groups(g.meter).iter().map(|s| if *s > 0 && rng.chance(0.5) { bs + s - u / 2 } else { bs + s }).collect()
                                }
                            }
                        };
                        for t in ticks {
                            if t >= c.t && t < end {
                                let d = if comp == 2 { (u / 2).max(1) } else if comp == 3 { (u / 4).max(1) } else { (u * 3 / 4).max(1) };
                                hits.push((t, d.min(end - t), 0));
                            }
                        }
                        b += 1;
                    }
                }
                _ => {}
            }
            if hits.is_empty() && comp <= 5 {
                hits.push((c.t, (end - c.t).max(1), 0));
            }
            if comp <= 5 {
                for (t, d, bonus) in hits {
                    let class = g.class_of(t);
                    for (i, m) in voicing.iter().enumerate() {
                        let vel = self.vel(&mut rng, class, ten, bonus - 20 - i as i32);
                        out.push(Note::new(2, t, d, *m, vel));
                    }
                }
            } else {
                // arpeggios: one note per grid step, climbing through two octaves of the chord
                let mut ladder: Vec<i32> = Vec::new();
                for oct in 0..2 {
                    for m in voicing.iter() {
                        ladder.push(m + 12 * oct);
                    }
                }
                ladder.sort_unstable();
                let n = ladder.len();
                let mut i = 0u32;
                let mut t = c.t.div_ceil(g.step) * g.step;
                while t < end {
                    let pos = i as usize;
                    let at = if comp == 6 { pos % n } else { let cyc = pos % (2 * n - 2); if cyc < n { cyc } else { 2 * n - 2 - cyc } };
                    let class = g.class_of(t);
                    if i == 0 || rng.chance(0.55 + 0.45 * self.e.dens) {
                        let d = ((g.step as f32) * (0.4 + 0.5 * self.e.gate)).max(1.0) as u32;
                        out.push(Note::new(2, t, d.min(end - t), ladder[at], self.vel(&mut rng, class, ten, -18)));
                    }
                    i += 1;
                    t += g.step;
                }
            }
        }
        out
    }
}

/// Voice-leading: the inversion and octave of `tones` nearest to the previous chord (or to the middle of the keyboard).
fn voice(prev: &[i32], tones: &[i32]) -> Vec<i32> {
    let mut best: Vec<i32> = tones.to_vec();
    let mut bd = i32::MAX;
    for inv in 0..tones.len() {
        for shift in [-12, 0, 12] {
            let mut c: Vec<i32> = tones.iter().enumerate().map(|(i, m)| (if i < inv { m + 12 } else { *m }) + shift).collect();
            c.sort_unstable();
            if c[0] < 43 || c[c.len() - 1] > 79 {
                continue;
            }
            let d: i32 = if prev.is_empty() {
                (c.iter().sum::<i32>() / c.len() as i32 - 60).abs()
            } else {
                c.iter().zip(prev.iter().cycle()).map(|(a, b)| (a - b).abs()).sum()
            };
            if d < bd {
                bd = d;
                best = c;
            }
        }
    }
    best
}

/// Splits some notes into two, three or four equal hits (a ratchet). `min_d`: the shortest note that may be split.
pub fn ratchets(notes: &mut Vec<Note>, rng: &mut Rng, prob: f32, min_d: u32) {
    if prob <= 0.0 {
        return;
    }
    let mut extra = Vec::new();
    for n in notes.iter_mut() {
        if n.d >= min_d && rng.chance(prob * if n.v > 60 { 1.0 } else { 0.3 }) {
            let r = if n.d >= 24 { *[2, 2, 3, 4].get(rng.below(4) as usize).unwrap_or(&2) } else { 2 };
            let sub = (n.d / r).max(1);
            if sub * r > n.d {
                continue;
            }
            let (t0, v0) = (n.t, n.v);
            n.d = sub;
            for i in 1..r {
                let mut m = *n;
                m.t = t0 + i * sub;
                m.v = ((v0 as f32) * (1.0 - 0.1 * i as f32)).max(1.0) as u8;
                extra.push(m);
            }
        }
    }
    notes.extend(extra);
}

/// Builds the whole pattern.
pub fn generate(spec: &Spec, layers: &Layers, prev: &Pattern, taught: &[u8]) -> (Pattern, GenInfo) {
    let seed = spec.v[P_SEED] as u64;
    let lane_seed = |l: usize| mix(mix(seed, 0xFAB0 + l as u64), layers.salt[l] as u64);
    let mut hrng = Rng::new(mix(mix(seed, 0xFAB9), layers.salt[4] as u64));
    let ctx = Ctx::new(spec, &mut hrng);
    let g = ctx.g;
    let mut info = GenInfo { chords: ctx.chords.clone(), tension: ctx.tens.clone(), ..GenInfo::default() };
    let mut pat = Pattern::empty(&g);
    // the drums come first even when off: the bass locks to the kick of the same seed
    let mut dinfo = GenInfo::default();
    let drum_notes = ctx.drums(lane_seed(3), &mut dinfo);
    info.kicks = dinfo.kicks.clone();
    for l in 0..LANES {
        if layers.lock[l] {
            pat.notes.extend(prev.notes.iter().filter(|n| n.lane as usize == l && n.t < g.len).copied());
            continue;
        }
        if !spec.on(l) {
            continue;
        }
        let mut notes = match l {
            0 => ctx.lead(lane_seed(0), &mut info, prev, taught),
            1 => ctx.bass(lane_seed(1), &dinfo.kicks),
            2 => ctx.chords_lane(lane_seed(2)),
            _ => drum_notes.clone(),
        };
        if notes.is_empty() {
            // a lane that is on always says something: one note on the first step
            let c = ctx.chord_at(0);
            let t = chord_tones(&ctx.cl, &c, if l == 1 { 40 } else { 60 });
            let p = if l == 3 { KICK as i32 } else { t[0] };
            notes.push(Note::new(l, 0, g.step, p, 100));
        }
        // humanize: small shifts in time, never on the downbeat of the first bar
        let h = ctx.e.human;
        if h > 0.0 {
            let mut hr = Rng::new(mix(lane_seed(l), 0x4A4D));
            let amp = if l == 3 { 2.5 } else { 4.0 } * h;
            for n in notes.iter_mut() {
                if n.t == 0 {
                    continue;
                }
                let dt = (hr.sym() * amp).round() as i32;
                n.t = (n.t as i32 + dt).clamp(0, g.len as i32 - 1) as u32;
            }
        }
        pat.notes.extend(notes);
    }
    pat.tidy(mono_lanes(spec));
    (pat, info)
}

#[cfg(test)]
#[path = "gens_tests.rs"]
mod tests;
