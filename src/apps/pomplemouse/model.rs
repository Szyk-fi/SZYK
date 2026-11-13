//! What every instrument model has in common: the trait the processor drives, a voice book for the polyphonic ones and
//! the note stack the monophonic ones share.

use super::dsp::*;
use super::params::*;

pub const WAVES: &[&str] = &["TRI", "SAW", "SQR", "PULSE"];

/// What a model needs to know each block.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    pub sr: f32,
    pub bpm: f32,
    /// semitones of bend and V/Oct added to every voice
    pub bend_st: f32,
    /// mod wheel 0..1
    pub wheel: f32,
    /// the beat at the first sample of the block
    pub beat: f64,
    /// running transport
    pub running: bool,
}

impl Default for Ctx {
    fn default() -> Self {
        Ctx { sr: 48_000.0, bpm: 120.0, bend_st: 0.0, wheel: 0.0, beat: 0.0, running: false }
    }
}

/// What a model tells the screen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tel {
    /// the cutoff (Hz) of the loudest voice
    pub cut: f32,
    /// its envelope level 0..1
    pub env: f32,
    /// an extra modulation reading 0..1 (the motion position, the vowel, the engine ...)
    pub aux: f32,
}

pub trait Model: Send {
    /// New control positions (this layer's `NP` slots), once per block.
    fn set(&mut self, n: &[f32], c: &Ctx);
    fn note_on(&mut self, note: u8, vel: f32, legato: bool, accent: bool);
    fn note_off(&mut self, note: u8);
    fn all_off(&mut self);
    /// Overwrites `l` and `r` with the model's output. `input` is the voice input (may be empty).
    fn render(&mut self, l: &mut [f32], r: &mut [f32], input: &[f32]);
    fn voices(&self) -> usize;
    fn tel(&self) -> Tel {
        Tel::default()
    }
    /// The sustain pedal (only the piano listens).
    fn pedal(&mut self, _down: bool) {}
}

/// Four band-limited waveforms by index (see `WAVES`).
#[inline]
pub fn wave4(w: usize, p: f32, dt: f32, pw: f32) -> f32 {
    match w {
        0 => tri(p),
        1 => saw(p, dt),
        2 => pulse(p, dt, 0.5),
        _ => pulse(p, dt, pw),
    }
}

/// Keeps track of which voice holds which note.
pub struct Book<const N: usize> {
    pub note: [u8; N],
    /// 0 free, 1 releasing, 2 held
    pub state: [u8; N],
    pub born: [u32; N],
    tick: u32,
}

impl<const N: usize> Default for Book<N> {
    fn default() -> Self {
        Book { note: [0; N], state: [0; N], born: [0; N], tick: 0 }
    }
}

impl<const N: usize> Book<N> {
    pub fn alloc(&mut self, note: u8, limit: usize) -> usize {
        let lim = limit.clamp(1, N);
        self.tick = self.tick.wrapping_add(1);
        if let Some(i) = (0..lim).find(|&i| self.state[i] == 2 && self.note[i] == note) {
            self.born[i] = self.tick;
            return i;
        }
        let age: [u32; N] = std::array::from_fn(|i| self.tick.wrapping_sub(self.born[i]));
        let i = pick_voice(&self.state[..lim], &age[..lim]);
        self.note[i] = note;
        self.state[i] = 2;
        self.born[i] = self.tick;
        i
    }
    /// Marks the voices holding `note` as releasing (unless `hold`, the pedal, keeps them); returns whether any did.
    pub fn release(&mut self, note: u8, hold: bool) -> bool {
        let mut any = false;
        for i in 0..N {
            if self.state[i] == 2 && self.note[i] == note {
                any = true;
                if !hold {
                    self.state[i] = 1;
                }
            }
        }
        any
    }
    pub fn free(&mut self, i: usize) {
        self.state[i] = 0;
    }
    pub fn count(&self) -> usize {
        self.state.iter().filter(|s| **s != 0).count()
    }
    pub fn clear(&mut self) {
        self.state = [0; N];
    }
}

/// Held notes of a monophonic voice, most recent on top.
#[derive(Clone, Copy)]
pub struct NoteStack {
    notes: [u8; 16],
    n: usize,
}

impl Default for NoteStack {
    fn default() -> Self {
        NoteStack { notes: [0; 16], n: 0 }
    }
}

impl NoteStack {
    pub fn push(&mut self, note: u8) {
        self.remove(note);
        if self.n == 16 {
            self.notes.copy_within(1.., 0);
            self.n = 15;
        }
        self.notes[self.n] = note;
        self.n += 1;
    }
    /// Removes `note`; returns the note now on top, if any.
    pub fn remove(&mut self, note: u8) -> Option<u8> {
        if let Some(i) = self.notes[..self.n].iter().position(|x| *x == note) {
            self.notes.copy_within(i + 1..self.n, i);
            self.n -= 1;
        }
        self.top()
    }
    pub fn top(&self) -> Option<u8> {
        if self.n > 0 { Some(self.notes[self.n - 1]) } else { None }
    }
    pub fn len(&self) -> usize {
        self.n
    }
    pub fn clear(&mut self) {
        self.n = 0;
    }
    /// The lowest and highest held notes (for the duophonic voice assignment).
    pub fn extremes(&self) -> Option<(u8, u8)> {
        let s = &self.notes[..self.n];
        Some((*s.iter().min()?, *s.iter().max()?))
    }
}

/// The control positions as a fixed array (a panel is always `NP` long).
pub fn panel_of(n: &[f32]) -> [f32; NP] {
    std::array::from_fn(|i| n.get(i).copied().unwrap_or(0.0))
}

/// A one-pole smoother for a control that would otherwise zipper.
#[derive(Clone, Copy, Default)]
pub struct Smooth {
    pub v: f32,
    init: bool,
}
impl Smooth {
    #[inline]
    pub fn to(&mut self, target: f32, a: f32) -> f32 {
        if !self.init {
            self.v = target;
            self.init = true;
        }
        self.v += (target - self.v) * a;
        self.v
    }
}

/// The note handling every monophonic model shares: last-note priority, legato (no retrigger while a note is held)
/// and glide, with a filter envelope and an amplifier envelope.
#[derive(Clone, Copy)]
pub struct Mono {
    pub stack: NoteStack,
    pub cur: f32,
    pub tgt: f32,
    pub gate: bool,
    pub vel: f32,
    pub accent: f32,
    /// per control tick (every 8 samples)
    pub glide_a: f32,
    pub fenv: Env,
    pub aenv: Env,
}

impl Mono {
    pub fn new() -> Self {
        Mono { stack: NoteStack::default(), cur: 48.0, tgt: 48.0, gate: false, vel: 1.0, accent: 0.0, glide_a: 1.0, fenv: Env::default(), aenv: Env::default() }
    }
    pub fn set_glide(&mut self, g: f32, sr: f32) {
        self.glide_a = if g <= 0.0015 { 1.0 } else { coef_t(g, sr / 8.0) };
    }
    pub fn on(&mut self, note: u8, vel: f32, legato: bool, accent: bool) {
        let overlap = self.gate && self.stack.len() > 0;
        self.stack.push(note);
        self.tgt = note as f32;
        if self.aenv.idle() {
            self.cur = self.tgt;
        }
        if !(overlap || (legato && self.gate)) {
            self.fenv.on();
            self.aenv.on();
        }
        self.gate = true;
        self.vel = 0.55 + 0.45 * vel;
        self.accent = if accent { 1.0 } else { 0.0 };
    }
    pub fn off(&mut self, note: u8) {
        match self.stack.remove(note) {
            Some(top) => self.tgt = top as f32,
            None => {
                self.gate = false;
                self.fenv.off();
                self.aenv.off();
            }
        }
    }
    pub fn kill(&mut self) {
        self.stack.clear();
        self.gate = false;
        self.fenv.kill();
        self.aenv.kill();
    }
    /// Slews the pitch one control tick.
    #[inline]
    pub fn glide(&mut self) -> f32 {
        self.cur += (self.tgt - self.cur) * self.glide_a;
        self.cur
    }
}
