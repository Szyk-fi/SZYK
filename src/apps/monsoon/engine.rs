//! Monsoon's engine: the weather, the drops, the groove and the thunder. Everything is a fixed array; nothing here
//! allocates after `new` (which builds the room) and nothing can panic on the audio thread.

use super::super::szyk_kit::libm;
use super::super::szyk_kit::math::*;
use super::super::szyk_kit::{Controls, Room, RoveSynth};
use super::{CHORD_SETS, FORECAST, RIPPLES};
use crate::util::AtomicF32;

const VOICES: usize = 48;
const BOOMS: usize = 4;
const PENDING: usize = 32;
const TAU: f32 = core::f32::consts::TAU;
/// The three weather cycles, in seconds.
const CYCLES: [f32; 3] = [437.0, 173.0, 61.0];
const WEIGHTS: [f32; 3] = [0.5, 0.3, 0.2];

/// Per Surface set, per row of surfaces (high to low): semitones above the root, the second partial's ratio and level,
/// the ring time in seconds, and where the pitch starts from (a puddle's "bloop" rises into its note from below 1, a
/// sub drop falls into it from above 1).
pub const MATERIAL: [[(f32, f32, f32, f32, f32); 4]; 8] = [
    // Rain: glass, tin, wood, puddles (the original).
    [(36.0, 2.76, 0.35, 0.55, 1.0), (24.0, 1.51, 0.6, 0.22, 1.0), (12.0, 2.0, 0.15, 0.07, 1.0), (12.0, 0.0, 0.0, 0.14, 0.62)],
    // Chimes: long, high and glassy.
    [(48.0, 2.76, 0.3, 1.4, 1.0), (36.0, 4.1, 0.25, 0.9, 1.0), (36.0, 2.0, 0.2, 0.5, 1.0), (24.0, 3.0, 0.2, 0.35, 1.0)],
    // Metal: a roof, short and bright with inharmonic partials.
    [(36.0, 2.4, 0.5, 0.12, 1.0), (24.0, 1.66, 0.7, 0.09, 1.0), (24.0, 3.2, 0.6, 0.05, 1.0), (12.0, 1.51, 0.5, 0.18, 1.0)],
    // Wood: marimba and temple blocks.
    [(24.0, 4.0, 0.12, 0.28, 1.0), (12.0, 3.9, 0.1, 0.22, 1.0), (12.0, 2.0, 0.1, 0.12, 1.0), (0.0, 2.0, 0.2, 0.2, 1.0)],
    // Sub: bass drops that fall into their note.
    [(0.0, 1.0, 0.3, 0.7, 1.9), (-12.0, 2.0, 0.2, 1.2, 1.7), (12.0, 1.0, 0.1, 0.5, 1.5), (-12.0, 1.0, 0.0, 1.6, 2.1)],
    // Music box: comb tines.
    [(48.0, 4.0, 0.15, 0.8, 1.0), (36.0, 5.4, 0.2, 0.6, 1.0), (36.0, 3.0, 0.15, 0.5, 1.0), (24.0, 4.0, 0.1, 0.4, 1.0)],
    // Frozen: tiny glass ticks.
    [(48.0, 2.76, 0.5, 0.12, 1.0), (36.0, 3.2, 0.4, 0.08, 1.0), (48.0, 1.5, 0.3, 0.05, 1.0), (36.0, 5.0, 0.2, 0.18, 1.0)],
    // Tins: cans.
    [(24.0, 1.51, 0.6, 0.2, 1.0), (24.0, 2.3, 0.5, 0.14, 1.0), (12.0, 1.51, 0.6, 0.1, 1.0), (12.0, 1.7, 0.4, 0.3, 1.0)],
];

/// The eaves that always drip once it rains at all (Groove 0): surface, beats between drips, and how hard it must rain.
const EAVES: [(usize, f32, f32); 3] = [(5, 1.0, 0.05), (10, 0.75, 0.25), (0, 1.5, 0.45)];
/// A bucket's rate: beats between drips by column, times this by row.
const BUCKET_BEATS: [f32; 4] = [1.0, 0.5, 0.75, 2.0 / 3.0];
const BUCKET_ROWS: [f32; 4] = [0.5, 1.0, 1.0, 2.0];

/// One groove: steps to the beat, and three lanes (the kick, the middle, the hat) of one digit a step: 0 nothing,
/// 1 a ghost, 2 a drip, 3 an accent. A lane repeats at its own length, so the Poly groove drifts across the bar.
pub struct Groove {
    pub per_beat: f32,
    pub lanes: [&'static [u8]; 3],
}

pub const GROOVE_TABLE: [Groove; 8] = [
    Groove { per_beat: 4.0, lanes: [b"", b"", b""] },
    Groove { per_beat: 4.0, lanes: [b"3000300030003000", b"0000200000002000", b"2020202020202020"] },
    Groove { per_beat: 4.0, lanes: [b"3000000030000000", b"0000000200000020", b"0020002000200020"] },
    Groove { per_beat: 4.0, lanes: [b"3000001000300010", b"0000300000020300", b"1010101110101101"] },
    Groove { per_beat: 3.0, lanes: [b"300000300000", b"000200000200", b"202202202202"] },
    Groove { per_beat: 4.0, lanes: [b"3000000030000000", b"200100200100", b"2010201020"] },
    Groove { per_beat: 4.0, lanes: [b"3000000000000000", b"0000000000002000", b"0000100000001000"] },
    Groove { per_beat: 4.0, lanes: [b"3010301030103011", b"0201020102010201", b"2222222222222222"] },
];
/// The loudness of a groove step by its digit.
const STEP_AMP: [f32; 4] = [0.0, 0.17, 0.42, 0.72];
/// The surface a lane drips on, before the column: the puddles, the wood, the glass.
const LANE_ROW: [usize; 3] = [12, 8, 0];

/// How loud each Thunder setting is.
const THUNDER_LEVEL: [f32; 7] = [0.0, 0.55, 1.0, 1.1, 0.9, 1.0, 1.0];

#[derive(Clone, Copy, Default)]
struct Voice {
    on: bool,
    /// Samples until it starts (a drop lands somewhere inside the block, not at its start).
    wait: u32,
    ph1: f32,
    ph2: f32,
    w1: f32,
    w2: f32,
    /// The pitch slides by this factor a sample for `slide` more samples.
    glide: f32,
    slide: u32,
    g2: f32,
    amp: f32,
    decay: f32,
    rise: f32,
    left: f32,
    right: f32,
}

#[derive(Clone, Copy, Default)]
struct Ripple {
    x: f32,
    y: f32,
    age: f32,
    strength: f32,
}

/// A groove drip waiting for its moment (a swung step, a loose one) more than a block ahead.
#[derive(Clone, Copy, Default)]
struct Pending {
    on: bool,
    t: f32,
    surface: u8,
    amp: f32,
}

/// One thunder event: a sine at the pitch and a second partial under rolling noise, with an optional crack (a burst
/// of high noise) and a thump (a falling pitched tick) at the front.
#[derive(Clone, Copy, Default)]
struct Boom {
    on: bool,
    attacking: bool,
    env: f32,
    rise: f32,
    fall: f32,
    level: f32,
    ph1: f32,
    ph2: f32,
    w1: f32,
    w2: f32,
    tone: f32,
    noise: f32,
    lp: [f32; 2],
    cut: f32,
    lfo: [f32; 2],
    lfo_w: [f32; 2],
    depth: f32,
    crack: f32,
    crack_fall: f32,
    thump: f32,
    thump_fall: f32,
    ph3: f32,
    w3: f32,
    prev: f32,
    pan: f32,
}

pub struct Monsoon {
    sr: f32,
    rng: Rng,
    voices: [Voice; VOICES],
    ripples: [Ripple; RIPPLES],
    next_ripple: usize,
    // The weather.
    phase: [f32; 3],
    bias: f32,
    change: f32,
    held: bool,
    /// Raining by itself. When false only buckets and played drops sound, and the weather waits.
    running: bool,
    rain: f32,
    // The rain.
    until_drop: f32,
    eaves: [f32; 3],
    buckets: [f32; 16],
    pads: [f32; 16],
    lock: f32,
    beat: f32,
    root: f32,
    chord: usize,
    wind: f32,
    wind_s: f32,
    // The kit.
    tuning: usize,
    surface: usize,
    groove: usize,
    swing: f32,
    thunder_kind: usize,
    trim: f32,
    trim_s: f32,
    // The groove: the position in beats, the step last shown, and drips waiting.
    pos: f64,
    step: f32,
    pending: [Pending; PENDING],
    // The storm.
    until_flash: f32,
    strike: bool,
    /// A strike asked for with Thunder on the beat, waiting for the next beat.
    strike_wait: bool,
    flash: f32,
    thunder_in: f32,
    thunder_in2: f32,
    booms: [Boom; BOOMS],
    glow: f32,
    gust: [[f32; 2]; 2],
    loud: f32,
    // The room.
    space: f32,
    space_s: f32,
    room: Room,
    /// Counters for the tests: drops that fell at random, and drips from eaves, buckets and the groove.
    pub drops: u32,
    pub drips: u32,
    /// Thunder events started.
    pub booms_started: u32,
    /// Groove drips that have fallen (the tests read when).
    pub groove_fired: u32,
}

fn fold(n: f32, lo: f32, hi: f32) -> f32 {
    let mut n = if n.is_finite() { n.clamp(0.0, 127.0) } else { lo };
    while n > hi {
        n -= 12.0;
    }
    while n < lo {
        n += 12.0;
    }
    n
}

fn floor_i64(x: f64) -> i64 {
    x.floor() as i64
}

impl Monsoon {
    /// Not for the audio thread: it allocates the room.
    pub fn new(sr: f32, seed: u32) -> Self {
        let mut rng = Rng(seed | 1);
        let phase = [0.5 + 0.5 * rng.bipolar(), 0.5 + 0.5 * rng.bipolar(), 0.5 + 0.5 * rng.bipolar()];
        let mut s = Self {
            sr,
            rng,
            voices: [Voice::default(); VOICES],
            ripples: [Ripple::default(); RIPPLES],
            next_ripple: 0,
            phase,
            bias: 0.4,
            change: 0.5,
            held: false,
            running: true,
            rain: 0.3,
            until_drop: 0.2,
            eaves: [0.0; 3],
            buckets: [0.0; 16],
            pads: [0.0; 16],
            lock: 0.7,
            beat: 0.5,
            root: 45.0,
            chord: 0,
            wind: 0.0,
            wind_s: 0.0,
            tuning: 0,
            surface: 0,
            groove: 0,
            swing: 0.0,
            thunder_kind: 2,
            trim: 1.0,
            trim_s: 1.0,
            pos: 0.0,
            step: -1.0,
            pending: [Pending::default(); PENDING],
            until_flash: 20.0,
            strike: false,
            strike_wait: false,
            flash: 0.0,
            thunder_in: -1.0,
            thunder_in2: -1.0,
            booms: [Boom::default(); BOOMS],
            glow: 0.0,
            gust: [[0.0; 2]; 2],
            loud: 0.0,
            space: 0.6,
            space_s: 0.6,
            room: Room::new(sr),
            drops: 0,
            drips: 0,
            booms_started: 0,
            groove_fired: 0,
        };
        s.set_rate(sr);
        s.rain = s.weather(0.0);
        s
    }

    /// A new sample rate: the room's lines change length. Nothing is allocated.
    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.room.set_rate(sr);
    }

    pub fn set(&mut self, root: f32, change: f32, lock: f32, space: f32, bpm: f32) {
        self.root = root;
        self.change = change;
        self.lock = lock;
        self.space = space;
        self.beat = 60.0 / bpm.clamp(30.0, 300.0);
    }

    /// The kit's rows: the chord set, the surfaces, the groove, the swing (0..1), the thunder, and the kit's loudness trim.
    pub fn set_kit(&mut self, tuning: usize, surface: usize, groove: usize, swing: f32, thunder: usize, trim: f32) {
        self.tuning = tuning.min(7);
        self.surface = surface.min(7);
        self.groove = groove.min(7);
        self.swing = clamp(swing, 0.0, 1.0);
        self.thunder_kind = thunder.min(6);
        self.trim = if trim.is_finite() { clamp(trim, 0.05, 4.0) } else { 1.0 };
    }

    pub fn run(&mut self, running: bool) {
        self.running = running;
    }

    /// One drop at `note` (a note number), on the material its register suggests. A note below C2 is thunder instead.
    pub fn play(&mut self, note: f32, vel: f32) {
        if note < 36.0 {
            let family = match self.thunder_kind {
                1 => 0,
                3 | 6 => 2,
                4 | 5 => 3,
                _ => 1,
            };
            self.start_boom(family, note, 0.5 + 0.5 * vel);
            self.flash = 1.0;
            return;
        }
        let row = if note < 48.0 { 3 } else if note < 60.0 { 2 } else if note < 72.0 { 1 } else { 0 };
        let col = (self.rng.next_u32() >> 30) as usize;
        self.drop_at(row * 4 + col, 0, 0.35 + 0.5 * vel, Some(note));
        self.drips += 1;
    }

    pub fn rain(&self) -> f32 {
        self.rain
    }

    /// For a test: every ringing drop stops now, leaving the wind, the thunder and the room.
    #[cfg(test)]
    pub fn silence_drops(&mut self) {
        for v in self.voices.iter_mut() {
            v.on = false;
        }
    }

    pub fn chord(&self) -> usize {
        self.chord
    }

    /// For a test: the pitch of surface `s` now.
    #[cfg(test)]
    pub fn note_of(&self, s: usize) -> f32 {
        self.note(s)
    }

    /// For a test: put the lightning's chord at `c`.
    #[cfg(test)]
    pub fn set_chord(&mut self, c: usize) {
        self.chord = c % 6;
    }

    pub fn flash(&self) -> f32 {
        self.flash
    }

    /// How loud the thunder is now (0..1), for the glow on the screen.
    pub fn boom(&self) -> f32 {
        self.glow
    }

    /// The groove's step (0..15), or -1 when there is no groove.
    pub fn step(&self) -> f32 {
        if self.groove == 0 { -1.0 } else { self.step }
    }

    /// The ripples (x, y, age, strength each), then the forecast.
    pub fn publish(&self, out: &[AtomicF32]) {
        for (i, r) in self.ripples.iter().enumerate() {
            out[i * 4].set(r.x);
            out[i * 4 + 1].set(r.y);
            out[i * 4 + 2].set(r.age);
            out[i * 4 + 3].set(r.strength);
        }
        for k in 0..FORECAST {
            out[RIPPLES * 4 + k].set(self.weather(k as f32 * 4.0));
        }
    }

    /// How hard it rains `ahead` seconds from now if the cycles keep their present timing: the three cycles
    /// added, moved up or down by the Weather setting, kept in 0..1.
    fn weather(&self, ahead: f32) -> f32 {
        let speed = self.speed();
        let mut w = 0.0;
        for k in 0..3 {
            w += WEIGHTS[k] * sin01(wrap01(self.phase[k] + ahead * speed / CYCLES[k]));
        }
        clamp(0.5 + 0.5 * w + (self.bias - 0.5) * 1.3, 0.0, 1.0)
    }

    /// How fast the weather's clock runs: stopped at Change 0, real time at 50%, four times that at 100%.
    fn speed(&self) -> f32 {
        if self.change <= 0.0 || self.held { 0.0 } else { libm::powf(16.0, self.change - 0.5) }
    }

    /// Move the weather on by `dt` seconds. The cycles' timing is nudged at random as it goes, which is what
    /// keeps it from repeating.
    pub fn weather_step(&mut self, dt: f32) {
        let speed = self.speed();
        for k in 0..3 {
            let drift = 1.0 + 0.5 * self.rng.bipolar();
            self.phase[k] = wrap01(self.phase[k] + dt * speed * drift / CYCLES[k]);
        }
        // The rain follows the weather over a couple of seconds, so a turn of the Weather dial is a change
        // in the air, not a switch.
        let target = self.weather(0.0);
        self.rain += (target - self.rain) * (dt / 1.5).min(1.0);
    }

    /// The pitch of surface `s`, as a note number: its column's note of the chord, in its row's octave.
    fn note(&self, s: usize) -> f32 {
        let (offset, tones, _) = CHORD_SETS[self.tuning][self.chord % 6];
        self.root + MATERIAL[self.surface][(s / 4) % 4].0 + ((offset + tones[s % 4]) % 12) as f32
    }

    /// A drop on surface `s`, `wait` samples into the block, with loudness `amp` (0..1).
    fn drop_on(&mut self, s: usize, wait: u32, amp: f32) {
        self.drop_at(s, wait, amp, None);
    }

    /// The same, at `pitch` instead of the surface's own note when one is given.
    fn drop_at(&mut self, s: usize, wait: u32, amp: f32, pitch: Option<f32>) {
        let (_, ratio, g2, ring, from) = MATERIAL[self.surface][(s / 4) % 4];
        // The fuller the rain, the shorter each drop rings.
        let seconds = ring * (1.0 - 0.5 * self.rain) * (0.8 + 0.4 * (0.5 + 0.5 * self.rng.bipolar()));
        let note = pitch.unwrap_or_else(|| self.note(s)) + 0.08 * self.rng.bipolar();
        let f = mtof(note).clamp(25.0, self.sr * 0.45 / from.max(1.0));
        let slide = if from != 1.0 { (0.05 * self.sr) as u32 } else { 0 };
        // Where it lands: its column, pushed across by the wind.
        let x = clamp((s % 4) as f32 * 0.25 + 0.125 + 0.1 * self.rng.bipolar(), 0.02, 0.98);
        let y = clamp(((s / 4) % 4) as f32 * 0.25 + 0.125 + 0.1 * self.rng.bipolar(), 0.02, 0.98);
        let pan = clamp(0.5 + (x - 0.5) * 0.9 + self.wind * 0.3, 0.0, 1.0);
        let slot = (0..VOICES).find(|i| !self.voices[*i].on).unwrap_or_else(|| {
            // All taken: the quietest one gives way.
            (0..VOICES).fold(0, |q, i| if self.voices[i].amp < self.voices[q].amp { i } else { q })
        });
        self.voices[slot] = Voice {
            on: true,
            wait,
            ph1: 0.0,
            ph2: 0.0,
            w1: f * from / self.sr,
            w2: (f * ratio).min(self.sr * 0.45) / self.sr,
            glide: if slide > 0 { libm::powf(1.0 / from, 1.0 / slide as f32) } else { 1.0 },
            slide,
            g2,
            // The kit's loudness trim goes into each drop as it starts, so a drop already ringing keeps the loudness of the kit
            // it began in and a switch between kits steps nothing.
            amp: amp * self.trim,
            decay: libm::expf(-6.9 / (seconds.max(0.01) * self.sr)),
            rise: 0.0,
            left: libm::sqrtf(1.0 - pan),
            right: libm::sqrtf(pan),
        };
        self.ripples[self.next_ripple] = Ripple { x, y, age: 0.0, strength: amp };
        self.next_ripple = (self.next_ripple + 1) % RIPPLES;
    }

    /// A drip of the groove at `t` seconds into the block: now if that is inside it, else waiting.
    fn schedule(&mut self, t: f32, dt: f32, surface: usize, amp: f32) {
        self.drips += 1;
        if t < dt {
            self.groove_fired += 1;
            self.drop_on(surface, (t.max(0.0) * self.sr) as u32, amp);
        } else if let Some(p) = self.pending.iter_mut().find(|p| !p.on) {
            *p = Pending { on: true, t: t - dt, surface: surface as u8, amp };
        }
    }

    /// One step of the groove, `base` seconds into the block.
    fn groove_step(&mut self, step: i64, base: f32, dt: f32) {
        let g = &GROOVE_TABLE[self.groove];
        let period = self.beat / g.per_beat;
        let odd = g.per_beat > 3.5 && step % 2 != 0;
        let delay = if odd { self.swing * 0.333 * period } else { 0.0 };
        let loose = 0.35 * (1.0 - self.lock);
        // Ghost drips: quiet extra ones on the empty steps of the middle and the hat, more in heavier rain.
        let ghost = 0.06 + 0.2 * self.rain;
        self.step = step.rem_euclid(16) as f32;
        for lane in 0..3 {
            let pat = g.lanes[lane];
            if pat.is_empty() {
                continue;
            }
            let digit = pat[step.rem_euclid(pat.len() as i64) as usize].wrapping_sub(b'0').min(3) as usize;
            let digit = if digit == 0 && lane > 0 && 0.5 + 0.5 * self.rng.bipolar() < ghost { 1 } else { digit };
            if digit == 0 {
                continue;
            }
            let k = step.rem_euclid(64) as usize;
            let col = (k * (lane + 1) + k / 4) % 4;
            let amp = STEP_AMP[digit] * (1.0 - 0.35 * self.rain);
            let t = (base + delay + loose * period * 0.3 * self.rng.bipolar()).max(0.0);
            self.schedule(t, dt, LANE_ROW[lane] + col, amp);
        }
    }

    /// A thunder event of `family` (0 distant, 1 roll, 2 rumble, 3 crack) tuned to `note`, at `level`.
    fn start_boom(&mut self, family: u8, note: f32, level: f32) {
        let slot = (0..BOOMS).find(|i| !self.booms[*i].on).unwrap_or_else(|| (0..BOOMS).fold(0, |q, i| if self.booms[i].env < self.booms[q].env { i } else { q }));
        let sr = self.sr;
        let u = 0.5 + 0.5 * self.rng.bipolar();
        let u2 = 0.5 + 0.5 * self.rng.bipolar();
        let wobble = self.rng.bipolar();
        // (lowest pitch of the octave it sits in, attack s, length s, tone, noise, noise cutoff Hz, roll depth,
        // the second partial's ratio, where it sits in the stereo image)
        let (lo, attack, len, tone, noise, cut_hz, depth, ratio, pan) = match family {
            0 => (40.0, 1.4, 7.0, 0.6, 0.7, 60.0, 0.5, 1.5, 0.5 + 0.3 * wobble),
            1 => (34.0, 0.3, 4.5, 1.0, 1.0, 100.0, 0.55, 1.5, 0.5 + 0.2 * wobble),
            2 => (26.0, 0.5, 7.5, 1.2, 1.0, 55.0, 0.4, 2.0, 0.5),
            _ => (46.0, 0.004, 1.6, 0.3, 0.5, 140.0, 0.3, 2.0, 0.5 + 0.3 * wobble),
        };
        let f1 = mtof(fold(note, lo, lo + 12.0));
        self.booms[slot] = Boom {
            on: true,
            attacking: true,
            env: 0.0,
            rise: 1.0 / (attack * sr),
            fall: libm::expf(-6.9 / (len * sr)),
            level: clamp(level, 0.0, 1.5) * THUNDER_LEVEL[self.thunder_kind.max(1)] * self.trim,
            ph1: 0.0,
            ph2: 0.0,
            w1: f1 / sr,
            w2: (f1 * ratio).min(sr * 0.4) / sr,
            tone,
            noise,
            lp: [0.0; 2],
            cut: (TAU * cut_hz / sr).min(0.5),
            lfo: [u, u2],
            lfo_w: [(0.9 + 1.4 * u2) / sr, (2.3 + 2.0 * u) / sr],
            depth,
            crack: if family == 3 { 1.0 } else { 0.0 },
            crack_fall: libm::expf(-1.0 / (0.06 * sr)),
            thump: if family == 3 { 1.0 } else { 0.0 },
            thump_fall: libm::expf(-1.0 / (0.35 * sr)),
            ph3: 0.0,
            w3: (mtof(fold(note, 50.0, 62.0)) / sr).min(0.4),
            prev: 0.0,
            pan: clamp(pan, 0.1, 0.9),
        };
        self.booms_started += 1;
    }

    /// The chord's tonic as a pitch, for the thunder to be tuned to.
    fn tonic(&self) -> f32 {
        self.root + CHORD_SETS[self.tuning][self.chord % 6].0 as f32
    }

    /// The lightning: a flash, the chord moves, and the thunder is on its way (later the further off the strike was).
    fn do_strike(&mut self) {
        self.until_flash = 25.0 * (0.6 + 0.8 * (0.5 + 0.5 * self.rng.bipolar()));
        self.flash = 1.0;
        // The chord moves to one of the other five.
        self.chord = (self.chord + 1 + (self.rng.next_u32() % 5) as usize) % 6;
        let u = 0.5 + 0.5 * self.rng.bipolar();
        self.thunder_in = match self.thunder_kind {
            1 => 1.5 + 2.5 * u,
            2 => 0.4 + 1.8 * u,
            3 => 0.5 + 1.5 * u,
            4 => 0.05 + 0.25 * u,
            5 => 0.05 + 0.15 * u,
            // On the beat: two or four whole beats after the strike, which itself waited for a beat.
            6 => self.beat * if u < 0.5 { 2.0 } else { 4.0 },
            _ => -1.0,
        };
    }

    /// The thunder arrives: the family the Thunder row names, tuned to the chord the lightning moved to.
    fn thunder_now(&mut self) {
        let tonic = self.tonic();
        match self.thunder_kind {
            1 => self.start_boom(0, tonic, 1.0),
            2 => self.start_boom(1, tonic, 1.0),
            3 | 6 => self.start_boom(2, tonic, 1.0),
            4 => self.start_boom(3, tonic, 1.0),
            5 => {
                self.start_boom(3, tonic, 1.0);
                self.thunder_in2 = 0.35;
            }
            _ => {}
        }
    }

    /// Everything that happens once a block: the weather, which drops fall in this block, the groove, lightning.
    fn block(&mut self, frames: usize) {
        let dt = frames as f32 / self.sr;
        for r in self.ripples.iter_mut() {
            r.age += dt;
        }
        // What a kit change glides: the room, the wind and the loudness.
        self.space_s += (self.space - self.space_s) * (dt / 0.6).min(1.0);
        self.wind_s += (self.wind - self.wind_s) * (dt / 0.3).min(1.0);
        self.trim_s += (self.trim - self.trim_s) * (dt / 0.4).min(1.0);
        if self.running {
            self.weather_step(dt);
        }
        // The clock: the beat and the steps of the groove come from one position, in beats.
        let old = self.pos;
        self.pos += (dt / self.beat) as f64;
        let beat_crossed = floor_i64(old) != floor_i64(self.pos);
        // Drips that were waiting for a swung or loose step.
        for i in 0..PENDING {
            if self.pending[i].on {
                if self.pending[i].t < dt {
                    let p = self.pending[i];
                    self.pending[i].on = false;
                    self.groove_fired += 1;
                    self.drop_on(p.surface as usize, (p.t.max(0.0) * self.sr) as u32, p.amp);
                } else {
                    self.pending[i].t -= dt;
                }
            }
        }
        if self.running && self.groove > 0 && self.rain >= 0.03 {
            let pb = GROOVE_TABLE[self.groove].per_beat as f64;
            let mut s = floor_i64(old * pb) + 1;
            let end = self.pos * pb;
            while (s as f64) <= end {
                let base = ((s as f64 / pb - old) * self.beat as f64) as f32;
                self.groove_step(s, base.max(0.0), dt);
                s += 1;
            }
        }
        // Random rain: about one drop a second in a mist, about seventy in a storm, each quieter the more
        // there are. Where they fall leans with the wind.
        let rate = 0.8 * libm::powf(90.0, self.rain);
        if self.running {
            self.until_drop -= dt;
        }
        while self.until_drop <= 0.0 {
            let wait = ((self.until_drop + dt).max(0.0) * self.sr) as u32;
            let col = clamp(2.0 + 2.2 * self.rng.bipolar() + self.wind * 1.2, 0.0, 3.99) as usize;
            let row = (self.rng.next_u32() >> 30) as usize;
            let amp = (0.35 + 0.3 * (0.5 + 0.5 * self.rng.bipolar())) * (1.0 - 0.55 * self.rain);
            self.drop_on(row * 4 + col, wait, amp);
            self.drops += 1;
            let u = ((self.rng.next_u32() >> 8) as f32 + 1.0) / 16_777_217.0;
            self.until_drop += -libm::logf(u) / rate;
        }
        // The eaves (Groove 0) and the buckets: steady, in beats. Lock decides how exactly they keep time.
        let loose = 0.35 * (1.0 - self.lock);
        for k in 0..3 {
            let (surface, beats, needs) = EAVES[k];
            if self.rain < needs || !self.running || self.groove != 0 {
                self.eaves[k] = 0.0;
                continue;
            }
            self.eaves[k] -= dt;
            if self.eaves[k] <= 0.0 {
                let wait = ((self.eaves[k] + dt).max(0.0) * self.sr) as u32;
                self.drop_on(surface, wait, 0.5 * (1.0 - 0.3 * self.rain));
                self.drips += 1;
                self.eaves[k] += beats * self.beat * (1.0 + loose * self.rng.bipolar());
            }
        }
        for p in 0..16 {
            if self.pads[p] <= 0.02 {
                self.buckets[p] = 0.0; // the next press drips at once
                continue;
            }
            self.buckets[p] -= dt;
            if self.buckets[p] <= 0.0 {
                let wait = ((self.buckets[p] + dt).max(0.0) * self.sr) as u32;
                self.drop_on(p, wait, 0.45 + 0.4 * self.pads[p]);
                self.drips += 1;
                self.buckets[p] += BUCKET_BEATS[p % 4] * BUCKET_ROWS[p / 4] * self.beat * (1.0 + loose * self.rng.bipolar());
            }
        }
        // Lightning: by itself only in heavy rain (about every 25 s in a full storm), or when asked for. With
        // Thunder on the beat the strike itself waits for the next beat.
        if self.rain > 0.6 && self.running {
            self.until_flash -= dt * (self.rain - 0.6) / 0.4;
        }
        if self.until_flash <= 0.0 || self.strike {
            self.strike = false;
            self.until_flash = 25.0;
            if self.thunder_kind == 6 {
                self.strike_wait = true;
            } else {
                self.do_strike();
            }
        }
        if self.strike_wait && beat_crossed {
            self.strike_wait = false;
            self.do_strike();
        }
        self.flash *= libm::expf(-dt / 0.25);
        if self.thunder_in >= 0.0 {
            self.thunder_in -= dt;
            if self.thunder_in < 0.0 {
                self.thunder_now();
            }
        }
        if self.thunder_in2 >= 0.0 {
            self.thunder_in2 -= dt;
            if self.thunder_in2 < 0.0 {
                let tonic = self.tonic();
                self.start_boom(1, tonic, 0.8);
            }
        }
        // The room: about a second of tail in a mist, up to five in a storm with Space full.
        let t60 = 0.8 + 4.2 * self.space_s * (0.3 + 0.7 * self.rain);
        self.room.set_tail(t60);
    }
}

impl RoveSynth for Monsoon {
    fn note_on(&mut self, _note: u8, _vel: f32) {}
    fn note_off(&mut self, _note: u8) {}

    fn set_controls(&mut self, c: &Controls) {
        self.bias = 0.5 + 0.5 * c.joy_x;
        self.wind = c.joy_y;
        self.held = c.l1;
        self.strike |= c.r1;
        self.pads = c.pads;
    }

    fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        self.block(out.len() / channels);
        // Wind: a narrow low band of noise from 35% rain up, never more than a murmur.
        let wind_level = if self.running { clamp((self.rain - 0.35) / 0.65, 0.0, 1.0) * 0.07 } else { 0.0 };
        let f = 2.0 * libm::sinf(core::f32::consts::PI * (260.0 + 240.0 * self.rain) / self.sr);
        // The room is fed more, and the dry rain turned down a little, as the weather grows.
        let wet = self.space_s * (0.25 + 0.5 * self.rain);
        let dry = 1.0 / (1.0 + 0.6 * self.rain);
        let trim = self.trim_s;
        // The drops carry the kit's trim; the wind ducks under them as if they did not, so a kit's trim leaves its balance alone.
        let inv_trim = 1.0 / self.trim;
        let mut glow = 0.0f32;
        for frame in out.chunks_mut(channels) {
            let (mut l, mut r) = (0.0, 0.0);
            for v in self.voices.iter_mut() {
                if !v.on {
                    continue;
                }
                if v.wait > 0 {
                    v.wait -= 1;
                    continue;
                }
                v.rise = (v.rise + 1000.0 / self.sr).min(1.0);
                let s = (sin01(v.ph1) + v.g2 * sin01(v.ph2)) * v.amp * v.rise;
                v.ph1 = wrap01(v.ph1 + v.w1);
                v.ph2 = wrap01(v.ph2 + v.w2);
                if v.slide > 0 {
                    v.w1 *= v.glide;
                    v.slide -= 1;
                }
                v.amp *= v.decay;
                if v.amp < 0.0003 {
                    v.on = false;
                }
                l += s * v.left;
                r += s * v.right;
            }
            // How loud the drops are right now: the wind ducks under them.
            self.loud = (self.loud * 0.9995).max((fabs(l) + fabs(r)) * inv_trim);
            let duck = wind_level / (1.0 + 3.0 * self.loud);
            let mut airs = [0.0; 2];
            for (side, air) in airs.iter_mut().enumerate() {
                let g = &mut self.gust[side];
                let high = self.rng.bipolar() - g[0] - 0.6 * g[1];
                g[1] += f * high;
                g[0] += f * g[1];
                *air = g[1] * duck * (1.0 + (if side == 0 { -0.5 } else { 0.5 }) * self.wind_s) * trim;
            }
            // Thunder: tuned sines under rolling, low-passed noise, with a crack and a thump at the front of a crack.
            let n = self.rng.bipolar();
            let (mut tl, mut tr) = (0.0, 0.0);
            for b in self.booms.iter_mut() {
                if !b.on {
                    continue;
                }
                if b.attacking {
                    b.env += b.rise;
                    if b.env >= 1.0 {
                        b.env = 1.0;
                        b.attacking = false;
                    }
                } else {
                    b.env *= b.fall;
                    if b.env < 0.0005 {
                        b.on = false;
                    }
                }
                b.lfo[0] = wrap01(b.lfo[0] + b.lfo_w[0]);
                b.lfo[1] = wrap01(b.lfo[1] + b.lfo_w[1]);
                let roll = 1.0 - b.depth * (0.5 + 0.25 * sin01(b.lfo[0]) + 0.25 * sin01(b.lfo[1]));
                b.ph1 = wrap01(b.ph1 + b.w1);
                b.ph2 = wrap01(b.ph2 + b.w2);
                b.lp[0] += (n - b.lp[0]) * b.cut;
                b.lp[1] += (b.lp[0] - b.lp[1]) * b.cut;
                let tone = 0.7 * sin01(b.ph1) + 0.3 * sin01(b.ph2);
                let mut s = b.env * roll * (b.tone * 0.22 * tone + b.noise * 9.0 * b.lp[1]);
                if b.crack > 0.0005 {
                    b.crack *= b.crack_fall;
                    s += b.crack * (n - b.prev) * 0.35;
                }
                if b.thump > 0.0005 {
                    b.thump *= b.thump_fall;
                    b.ph3 = wrap01(b.ph3 + b.w3 * (0.6 + 0.4 * b.thump));
                    s += b.thump * sin01(b.ph3) * 0.3;
                }
                b.prev = n;
                let s = s * b.level;
                glow = glow.max(b.env * b.level * (0.5 + 0.5 * roll));
                tl += s * (1.0 - b.pan) * 1.4;
                tr += s * b.pan * 1.4;
            }
            let (l, r) = (l * 0.5 + airs[0] + tl, r * 0.5 + airs[1] + tr);

            // The room: four delay lines feeding each other through a lossless mix, a little duller each lap.
            let (wl, wr) = self.room.step(l, r);
            let (l, r) = (sat((l * dry + wl * wet) * 1.2), sat((r * dry + wr * wet) * 1.2));
            let (l, r) = if l.is_finite() && r.is_finite() { (l, r) } else { (0.0, 0.0) };
            if channels == 1 {
                frame[0] = (l + r) * 0.5;
            } else {
                for (c, o) in frame.iter_mut().enumerate() {
                    *o = if c % 2 == 0 { l } else { r };
                }
            }
        }
        self.glow = clamp(glow, 0.0, 1.0);
        if !self.loud.is_finite() {
            self.room.clear();
            self.loud = 0.0;
            self.gust = [[0.0; 2]; 2];
            for b in self.booms.iter_mut() {
                b.on = false;
            }
        }
    }
}
