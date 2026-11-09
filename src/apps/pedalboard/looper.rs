//! The looper family: a loop station (record, play, overdub, undo, half / double speed, reverse), a stutter that
//! repeats the last slice of what you played, a phrase catcher that grabs the last few seconds and loops them, and a
//! granular hold pad that freezes a chord into a sustained wash.
//!
//! Everything is preallocated in `new`: the loop and its undo layer are two fixed buffers of ten seconds, and an undo
//! is a pointer swap, so nothing here allocates or locks on the audio thread.

use super::defs::*;
use super::dsp::*;

/// Linear read of `buf[..len]` at a fractional position `pos` (0 <= pos < len), wrapping at the end.
#[inline]
fn read_wrap(buf: &[f32], pos: f32, len: usize) -> f32 {
    let i = pos as usize;
    let f = pos - i as f32;
    let a = buf[i % len];
    let b = buf[(i + 1) % len];
    a + (b - a) * f
}

/// Tempo-synced slice lengths: free, 1/4, 1/8, 1/16 of a beat at the board tempo.
fn beat_len(c: &Ctx, div: usize, free: f32) -> f32 {
    if div == 0 { free } else { 60.0 / c.bpm.max(20.0) * [1.0f32, 0.5, 0.25][(div - 1).min(2)] }
}

// ---------------------------------------------------------------- Loop Station
static LOOP_CTLS: [Ctl; 7] = [
    knob("LOOP LEVEL", 0.75, Unit::db(-18.0, 6.0)), knob("DECAY", 1.0, Unit::lin(0.6, 1.0, "", 100)),
    sw("MODE", &["STOP", "REC", "PLAY", "DUB"], 0), sw("SPEED", &["1/2", "1x", "2x"], 1), sw("DIRECTION", &["FWD", "REV"], 0),
    hknob("SEAM FADE", 0.3, Unit::lin(2.0, 40.0, " ms", 0)), dip("DRY MUTE", false),
];
pub struct LoopStation { a: Vec<f32>, u: Vec<f32>, len: usize, maxlen: usize, pos: f32, rec_i: usize, st: u8, knob: u8, undo_ok: bool, last_aux: bool, last_w: usize, lvl: Sm }
impl LoopStation {
    pub fn new(sr: f32) -> Self {
        let maxlen = (sr * 10.0) as usize;
        LoopStation { a: vec![0.0; maxlen], u: vec![0.0; maxlen], len: 0, maxlen, pos: 0.0, rec_i: 0, st: 0, knob: 0, undo_ok: false, last_aux: false, last_w: usize::MAX, lvl: Sm::new(1.0, 0.02, sr) }
    }
}
impl Pedal for LoopStation {
    fn reset(&mut self) { self.len = 0; self.st = 0; self.knob = 0; self.pos = 0.0; self.undo_ok = false; }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let mode = v[2] as u8;
        if mode != self.knob {
            match mode {
                1 => { self.len = 0; self.rec_i = 0; self.pos = 0.0; self.undo_ok = false; }
                3 => {
                    // a dub starts from a snapshot, so an undo (a pointer swap) brings the loop back as it was
                    if self.len > 0 { let n = self.len; self.u[..n].copy_from_slice(&self.a[..n]); self.undo_ok = true; }
                }
                _ => {}
            }
            if self.knob == 1 && mode != 1 {
                self.len = if self.rec_i >= 512 { self.rec_i } else { 0 };
                self.pos = 0.0;
            }
            if mode == 0 { self.pos = 0.0; }
            self.knob = mode;
            self.st = mode;
        }
        // the second footswitch is UNDO: every flip swaps the loop with the layer before the last dub
        if c.aux != self.last_aux {
            self.last_aux = c.aux;
            if self.undo_ok && self.len > 0 { std::mem::swap(&mut self.a, &mut self.u); }
        }
        let step = [0.5f32, 1.0, 2.0][(v[3] as usize).min(2)] * if v[4] > 0.5 { -1.0 } else { 1.0 };
        let fade = (v[5] * 1e-3 * c.sr).max(8.0);
        let g = db(v[0]);
        let decay = v[1];
        let mute_dry = v[6] > 0.5 && self.st >= 2;
        let LoopStation { a, len, maxlen, pos, rec_i, st, last_w, lvl, .. } = self;
        for s in io.iter_mut() {
            let x = *s;
            let mut out = if mute_dry { 0.0 } else { x };
            match *st {
                1 => {
                    if *rec_i < *maxlen { a[*rec_i] = x; *rec_i += 1; } else { *len = *maxlen; *pos = 0.0; *st = 2; }
                }
                2 | 3 if *len > 0 => {
                    let n = *len;
                    let p = *pos;
                    let edge = p.min(n as f32 - p);
                    let w = (edge / fade).min(1.0);
                    let l = lvl.next(g);
                    out += read_wrap(a, p, n) * w * l;
                    if *st == 3 {
                        let idx = p as usize % n;
                        if idx != *last_w {
                            *last_w = idx;
                            a[idx] = flush((a[idx] * decay + x).clamp(-4.0, 4.0));
                        }
                    }
                    *pos += step;
                    if *pos >= n as f32 { *pos -= n as f32; }
                    if *pos < 0.0 { *pos += n as f32; }
                }
                _ => {}
            }
            *s = out;
        }
    }
}
mk!(make_loop, LoopStation);

// ---------------------------------------------------------------- Stutter Box and Phrase Catch (the same retro-capture engine)
/// A ring that is always recording; when engaged it freezes and loops the last `slice` samples, with a short fade at the
/// seam, at a chosen rate (so pitch or speed) and direction, and a gate that chops the slice.
pub struct Catcher { ring: Vec<f32>, w: usize, on: bool, start: usize, slice: f32, ph: f32, gate: Sm, last_aux: bool, xf: f32 }
impl Catcher {
    pub fn new(sr: f32, secs: f32, xf: f32) -> Self {
        Catcher { ring: vec![0.0; (sr * secs) as usize + 8], w: 0, on: false, start: 0, slice: 1.0, ph: 0.0, gate: Sm::new(0.0, 0.004, sr), last_aux: false, xf }
    }
    /// One block: `len_s` slice length, `rate` playback ratio (negative = reverse), `gate_frac` how much of the slice sounds.
    pub fn run(&mut self, io: &mut [f32], aux: bool, len_s: f32, rate: f32, gate_frac: f32, mix: f32, c: &Ctx) {
        let rl = self.ring.len();
        if aux && !self.last_aux {
            let l = (len_s * c.sr).clamp(64.0, (rl - 4) as f32);
            self.slice = l;
            self.start = (self.w + rl - l as usize) % rl;
            self.ph = if rate < 0.0 { l - 1.0 } else { 0.0 };
            self.on = true;
        }
        if !aux && self.last_aux { self.on = false; }
        self.last_aux = aux;
        let xf = (self.xf * c.sr).max(8.0);
        for s in io.iter_mut() {
            let x = *s;
            if !self.on { self.ring[self.w] = x; self.w = (self.w + 1) % rl; }
            let open = if self.on { 1.0 } else { 0.0 };
            let gt = self.gate.next(open);
            if gt < 1.0e-4 { continue; }
            let l = self.slice;
            let edge = self.ph.min(l - self.ph);
            let win = (edge / xf).clamp(0.0, 1.0);
            let chop = if self.ph < gate_frac * l { 1.0 } else { 0.0 };
            let p = (self.start as f32 + self.ph) % rl as f32;
            let y = read_wrap(&self.ring, p, rl) * win * chop;
            self.ph += rate;
            if self.ph >= l { self.ph -= l; }
            if self.ph < 0.0 { self.ph += l; }
            *s = lerp(x, y, mix * gt);
        }
    }
}

static STUTTER_CTLS: [Ctl; 6] = [
    knob("LENGTH", 0.45, Unit::log(15.0, 600.0, " ms")), knob("PITCH", 0.5, Unit::lin(-12.0, 12.0, " st", 0)), knob("GATE", 1.0, Unit::pct()), knob("MIX", 1.0, Unit::pct()),
    sw("SYNC", &["FREE", "1/4", "1/8", "1/16"], 0), hknob("SEAM", 0.3, Unit::lin(1.0, 12.0, " ms", 0)),
];
pub struct Stutter { c: Catcher }
impl Stutter { pub fn new(sr: f32) -> Self { Stutter { c: Catcher::new(sr, 0.8, 0.003) } } }
impl Pedal for Stutter {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.c.xf = v[5] * 1e-3;
        let len = beat_len(c, v[4] as usize, v[0] * 1e-3).min(0.75);
        let rate = 2f32.powf(v[1] / 12.0);
        self.c.run(io, c.aux, len, rate, v[2].max(0.05), v[3], c);
    }
}
mk!(make_stutter, Stutter);

static CATCH_CTLS: [Ctl; 6] = [
    knob("LENGTH", 0.5, Unit::log(400.0, 4000.0, " ms")), knob("MIX", 1.0, Unit::pct()), sw("SPEED", &["1/2", "1x", "2x"], 1), sw("DIRECTION", &["FWD", "REV"], 0),
    hknob("SEAM", 0.5, Unit::lin(4.0, 60.0, " ms", 0)), hknob("LEVEL", 0.5, Unit::db(-12.0, 12.0)),
];
pub struct Phrase { c: Catcher, g: Sm }
impl Phrase { pub fn new(sr: f32) -> Self { Phrase { c: Catcher::new(sr, 4.2, 0.01), g: Sm::new(1.0, 0.02, sr) } } }
impl Pedal for Phrase {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.c.xf = v[4] * 1e-3;
        let rate = [0.5f32, 1.0, 2.0][(v[2] as usize).min(2)] * if v[3] > 0.5 { -1.0 } else { 1.0 };
        self.c.run(io, c.aux, v[0] * 1e-3, rate, 1.0, v[1], c);
        let g = db(v[5]);
        for s in io.iter_mut() { *s *= self.g.next(g); }
    }
}
mk!(make_phrase, Phrase);

// ---------------------------------------------------------------- Hold Pad (granular freeze)
static HOLD_CTLS: [Ctl; 6] = [
    knob("SIZE", 0.5, Unit::log(60.0, 500.0, " ms")), knob("SPREAD", 0.6, Unit::pct()), knob("TONE", 0.6, Unit::pct()), knob("LEVEL", 0.6, Unit::db(-18.0, 6.0)),
    hknob("RISE", 0.3, Unit::log(0.02, 2.5, " s")), hknob("FALL", 0.4, Unit::log(0.05, 3.0, " s")),
];
pub struct Hold { ring: Vec<f32>, w: usize, anchor: usize, frozen: bool, ph: [f32; 2], off: [f32; 2], rng: Noise, lp: OnePole, g: f32, last_aux: bool, region: f32 }
impl Hold {
    pub fn new(sr: f32) -> Self {
        let n = (sr * 1.0) as usize + 8;
        Hold { ring: vec![0.0; n], w: 0, anchor: 0, frozen: false, ph: [0.0, 0.5], off: [0.0; 2], rng: Noise::new(4242), lp: OnePole::lp(6000.0, sr), g: 0.0, last_aux: false, region: sr * 0.7 }
    }
}
impl Pedal for Hold {
    fn reset(&mut self) { self.g = 0.0; self.frozen = false; }
    fn set_right(&mut self, _sr: f32) { self.rng = Noise::new(777); self.ph = [0.25, 0.75]; }
    fn wide(&self) -> bool { false }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let rl = self.ring.len();
        if c.aux && !self.last_aux { self.frozen = true; self.anchor = self.w; }
        if !c.aux && self.last_aux { self.frozen = false; }
        self.last_aux = c.aux;
        self.lp.set(expmap(v[2], 900.0, 11000.0), c.sr);
        let size = (v[0] * 1e-3 * c.sr).clamp(256.0, self.region - 16.0);
        let rise = time_coef(v[4], c.sr);
        let fall = time_coef(v[5], c.sr);
        let level = db(v[3]);
        let spread = v[1];
        let Hold { ring, w, anchor, frozen, ph, off, rng, lp, g, region, .. } = self;
        for s in io.iter_mut() {
            let x = *s;
            if !*frozen { ring[*w] = x; *w = (*w + 1) % rl; }
            let target = if *frozen { 1.0 } else { 0.0 };
            *g += (target - *g) * if target > *g { rise } else { fall };
            if *g < 1.0e-4 { continue; }
            let mut wet = 0.0;
            for k in 0..2 {
                ph[k] += 1.0 / size;
                if ph[k] >= 1.0 {
                    ph[k] -= 1.0;
                    // each grain reads from a new place in the frozen second: spread 0 repeats the newest grain
                    off[k] = size + rng.uni() * (*region - size) * spread;
                }
                let win = 0.5 - 0.5 * (std::f32::consts::TAU * ph[k]).cos();
                let pos = (*anchor as f32 + rl as f32 - off[k] + ph[k] * size) % rl as f32;
                wet += read_wrap(ring, pos, rl) * win;
            }
            *s = x + lp.lowpass(wet) * *g * level;
        }
    }
}
mk!(make_hold, Hold);

pub static DEFS: [PedalDef; 4] = [
    PedalDef { id: "loop_station", name: "Loop Station", cat: Cat::Looper, ctls: &LOOP_CTLS, trails: true, aux: Some("UNDO"), ramp_face: false,
        look: look(0x1F2933, 0xFF6B6B, 0x0A0F14, 0xF0F4F8, 0xF2F6FA, 0xFF3B30, Case::Wide), make: make_loop,
        blurb: "Record up to ten seconds, play it back, overdub with a decay, undo the last layer, and run it at half or double speed or backwards." },
    PedalDef { id: "stutter_box", name: "Stutter Box", cat: Cat::Looper, ctls: &STUTTER_CTLS, trails: false, aux: Some("STUTTER"), ramp_face: false,
        look: look(0xE8742C, 0x2B1304, 0x2B1304, 0xFFE9D6, 0x1C0D02, 0x2EE0A0, Case::Compact), make: make_stutter,
        blurb: "Hold the footswitch and the last slice of your playing repeats; set its length, pitch, chop and tempo division." },
    PedalDef { id: "phrase_catch", name: "Phrase Catch", cat: Cat::Looper, ctls: &CATCH_CTLS, trails: false, aux: Some("CATCH"), ramp_face: false,
        look: look(0x3B5BA5, 0xE3ECFF, 0x0E1A38, 0xEAF0FF, 0xF3F6FF, 0xFFD23F, Case::Slab), make: make_phrase,
        blurb: "Tap and it grabs the last few seconds you played and loops them, at half or double speed, forwards or reversed." },
    PedalDef { id: "hold_pad", name: "Hold Pad", cat: Cat::Looper, ctls: &HOLD_CTLS, trails: true, aux: Some("HOLD"), ramp_face: false,
        look: look(0x5B3C88, 0xF0E1FF, 0x1C1030, 0xF4E9FF, 0xF7EFFF, 0x5CFFB0, Case::Round), make: make_hold,
        blurb: "Freezes the chord you just played into a smooth granular pad that you can play over, until you let go." },
];
