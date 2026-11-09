//! A synthesised guitar for auditioning pedals without a guitar: Karplus-Strong plucked strings with a pick
//! click, played as a looping riff of single notes and chords. It is the board's "Demo guitar" input (the bass is `bass.rs`) and the
//! source for the offline test renders. All buffers are fixed; `render` allocates nothing.

use super::dsp::*;

const VOICES: usize = 8;
const LEN: usize = 2048;

#[derive(Clone)]
struct Voice { buf: [f32; LEN], n: usize, i: usize, active: bool, ap: f32, lp: f32, damp: f32, click: f32, age: u32, frac_z: f32 }
impl Voice { fn new() -> Voice { Voice { buf: [0.0; LEN], n: 100, i: 0, active: false, ap: 0.0, lp: 0.0, damp: 0.5, click: 0.0, age: 0, frac_z: 0.0 } } }

pub struct Pluck { v: Vec<Voice>, next: usize, sr: f32, t: u32, step: usize, noise: Noise, bpm: f32 }
/// (steps from the start of the bar, [midi notes], velocity)
const RIFF: &[(f32, &[u8], f32)] = &[
    (0.0, &[40, 47, 52, 55, 59, 64], 0.9),
    (2.0, &[52], 0.6), (2.5, &[55], 0.6), (3.0, &[59], 0.7), (3.5, &[64], 0.7),
    (4.0, &[36, 43, 48, 52, 55, 64], 0.9),
    (6.0, &[48], 0.6), (6.5, &[52], 0.6), (7.0, &[55], 0.7), (7.5, &[60], 0.7),
    (8.0, &[43, 50, 55, 59, 62, 67], 0.95),
    (10.0, &[55], 0.6), (10.5, &[59], 0.6), (11.0, &[62], 0.7), (11.5, &[67], 0.8),
    (12.0, &[38, 45, 50, 54, 57, 62], 0.9),
    (14.0, &[50, 54, 57, 62], 0.8),
];
const STEPS: f32 = 16.0;

impl Pluck {
    pub fn new(sr: f32) -> Pluck { Pluck { v: vec![Voice::new(); VOICES], next: 0, sr, t: 0, step: 0, noise: Noise::new(1234), bpm: 92.0 } }
    pub fn set_rate(&mut self, sr: f32) { self.sr = sr; }
    pub fn restart(&mut self) {
        self.t = 0;
        self.step = 0;
        self.noise = Noise::new(1234);
        for v in self.v.iter_mut() { v.active = false; }
    }
    fn trigger(&mut self, midi: u8, vel: f32) {
        let f = 440.0 * 2f32.powf((midi as f32 - 69.0) / 12.0);
        let v = &mut self.v[self.next];
        self.next = (self.next + 1) % VOICES;
        // loop length in samples, minus the half-sample delay of the damping filter, with the remainder as an allpass
        let l = (self.sr / f - 0.5).max(4.0);
        let n = (l as usize).clamp(4, LEN - 1);
        let frac = l - n as f32;
        v.n = n; v.i = 0; v.active = true; v.age = 0; v.ap = frac; v.frac_z = 0.0;
        v.damp = 0.45 + 0.1 * vel; v.click = vel;
        let mut lp = 0.0;
        for k in 0..n {
            let w = self.noise.white();
            lp += 0.5 * (w - lp); // a pick excites the lows more than the highs
            v.buf[k] = lp * vel * 1.4;
        }
        v.lp = 0.0;
    }
    /// Fill `out` with the riff (mono, peak about 0.5).
    pub fn render(&mut self, out: &mut [f32]) {
        let step_len = (self.sr * 60.0 / self.bpm / 2.0) as u32; // eighth notes
        for o in out.iter_mut() {
            if self.t % step_len == 0 {
                let pos = (self.step % 32) as f32 * 0.5 * (STEPS / 16.0) * 1.0;
                for (at, notes, vel) in RIFF.iter() {
                    if (*at - pos).abs() < 0.01 {
                        for (k, m) in notes.iter().enumerate() { let _ = k; self.trigger(*m, *vel); }
                    }
                }
                self.step += 1;
            }
            self.t = self.t.wrapping_add(1);
            let mut s = 0.0;
            for v in self.v.iter_mut().filter(|v| v.active) {
                let n = v.n;
                let a = v.buf[v.i];
                let b = v.buf[(v.i + 1) % n];
                let c = v.buf[(v.i + 2) % n];
                // damping: two-point average; the fractional part of the loop length is a linear blend of two such reads
                let y1 = v.damp * a + (1.0 - v.damp) * b;
                let y2 = v.damp * b + (1.0 - v.damp) * c;
                let y = y1 * (1.0 - v.ap) + y2 * v.ap;
                v.buf[v.i] = flush(y * 0.9985);
                v.i = (v.i + 1) % n;
                s += a;
                v.age += 1;
                if v.age > (self.sr * 6.0) as u32 { v.active = false; }
            }
            *o = (s * 0.22).clamp(-1.0, 1.0);
        }
    }
}
