//! A synthesised bass guitar for auditioning pedals without a bass: the board's "Demo bass" input. A plucked-finger
//! string (Karplus-Strong with a variable-length delay line, so notes can slide), a round tone (soft finger
//! excitation, one-pole output filter), long sustain, and a four-bar funk/rock groove in E minor with ghost notes and
//! two slides, at 96 bpm. Range E1 (41.2 Hz) up to G3. All buffers are fixed; `render` allocates nothing.

use super::dsp::*;

const VOICES: usize = 4;
/// Delay-line length (a power of two). The lowest note, E1 at 41.2 Hz, needs `rate / 41.2` samples: 1165 at 48 kHz,
/// 2330 at 96 kHz, 4660 at 192 kHz, so 8192 holds it up to a 192 kHz device (and any lower rate).
const LEN: usize = 8192;
const MASK: usize = LEN - 1;
const BPM: f32 = 96.0;
/// Sixteenth notes in the loop (four bars of four beats).
const STEPS: usize = 64;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// A plain fingered note.
    Note,
    /// A muted, barely pitched thump (left hand lifted).
    Ghost,
    /// A note that glides to another pitch (midi, steps taken).
    Slide(u8, f32),
}
use Kind::*;

/// (sixteenth from the loop start, midi note, velocity, kind). E1 = 28 ... G3 = 55.
const RIFF: &[(usize, u8, f32, Kind)] = &[
    // bar 1: E
    (0, 28, 0.95, Note), (2, 28, 0.30, Ghost), (3, 28, 0.70, Note), (5, 28, 0.30, Ghost), (6, 40, 0.80, Note),
    (8, 28, 0.90, Note), (10, 31, 0.75, Note), (11, 31, 0.30, Ghost), (12, 33, 0.80, Note), (14, 35, 0.80, Note),
    // bar 2: A, with a slide up D to E
    (16, 33, 0.95, Note), (18, 33, 0.30, Ghost), (19, 33, 0.70, Note), (21, 33, 0.30, Ghost), (22, 45, 0.80, Note),
    (24, 33, 0.90, Note), (26, 36, 0.75, Note), (27, 36, 0.30, Ghost), (28, 38, 0.80, Slide(40, 2.0)), (30, 40, 0.85, Note),
    // bar 3: D
    (32, 38, 0.95, Note), (34, 38, 0.30, Ghost), (35, 38, 0.70, Note), (37, 38, 0.30, Ghost), (38, 50, 0.75, Note),
    (40, 38, 0.90, Note), (42, 43, 0.75, Note), (43, 43, 0.30, Ghost), (44, 45, 0.80, Note), (46, 47, 0.85, Note),
    // bar 4: turnaround, up to G3 and a long slide down to the low E
    (48, 28, 0.95, Note), (50, 28, 0.30, Ghost), (51, 40, 0.75, Note), (52, 43, 0.75, Note), (54, 52, 0.80, Note),
    (56, 55, 0.80, Note), (58, 43, 0.70, Note), (60, 40, 0.85, Slide(28, 3.0)),
];

#[derive(Clone)]
struct Voice {
    buf: Vec<f32>,
    w: usize,
    /// Loop delay in samples (less the half-sample the two-point average adds).
    d: f32,
    glide: f32,
    glide_left: u32,
    g_loop: f32,
    env: f32,
    rel: f32,
    active: bool,
    age: u32,
}
impl Voice {
    fn new() -> Voice { Voice { buf: vec![0.0; LEN], w: 0, d: 100.0, glide: 0.0, glide_left: 0, g_loop: 0.99, env: 1.0, rel: 1.0, active: false, age: 0 } }
}

pub struct Bass {
    v: Vec<Voice>,
    next: usize,
    sr: f32,
    /// Samples until the next sixteenth, and the sixteenth we are on.
    until: u32,
    step: usize,
    noise: Noise,
    tone: f32,
    tone_a: f32,
}

fn freq(midi: f32) -> f32 { 440.0 * 2f32.powf((midi - 69.0) / 12.0) }

impl Bass {
    pub fn new(sr: f32) -> Bass {
        let mut b = Bass { v: vec![Voice::new(); VOICES], next: 0, sr, until: 0, step: 0, noise: Noise::new(4321), tone: 0.0, tone_a: 0.1 };
        b.set_rate(sr);
        b
    }
    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
        // the round tone: a one-pole low-pass near 1.1 kHz
        self.tone_a = 1.0 - (-2.0 * std::f32::consts::PI * 1100.0 / self.sr.max(8000.0)).exp();
    }
    pub fn restart(&mut self) {
        self.until = 0;
        self.step = 0;
        self.noise = Noise::new(4321);
        self.tone = 0.0;
        self.next = 0;
        for v in self.v.iter_mut() { v.active = false; v.buf.fill(0.0); v.w = 0; }
    }
    fn trigger(&mut self, midi: u8, vel: f32, kind: Kind, step_len: u32) {
        // one string: whatever rings is damped by the new note
        for v in self.v.iter_mut().filter(|v| v.active) { v.rel = 0.9992; }
        let f0 = freq(midi as f32);
        let max_d = (LEN - 8) as f32;
        let d0 = (self.sr / f0 - 0.5).clamp(4.0, max_d);
        let (d1, glide_left) = match kind {
            Slide(to, steps) => ((self.sr / freq(to as f32) - 0.5).clamp(4.0, max_d), ((steps * step_len as f32) as u32).max(1)),
            _ => (d0, 0),
        };
        let slot = self.next;
        self.next = (self.next + 1) % VOICES;
        let ghost = kind == Ghost;
        // loop gain from a decay time that does not depend on the pitch (T60 about 4 s; a ghost note dies in a tenth)
        let t60 = if ghost { 0.12 } else { 4.0 };
        let g_loop = 10f32.powf(-3.0 / (t60 * f0.max(20.0)));
        let n = (d0.max(d1) as usize + 3).min(LEN - 2);
        let v = &mut self.v[slot];
        v.buf.fill(0.0);
        // finger excitation: noise, rounded by two one-poles, no DC, normalised to the velocity
        let mut lp = 0.0f32;
        let mut lp2 = 0.0f32;
        let mut mean = 0.0f32;
        for k in 0..n {
            let w = self.noise.white();
            lp += 0.14 * (w - lp);
            lp2 += 0.14 * (lp - lp2);
            v.buf[k] = lp2;
            mean += lp;
        }
        mean /= n as f32;
        let mut pk = 1.0e-6f32;
        for k in 0..n { v.buf[k] -= mean; pk = pk.max(v.buf[k].abs()); }
        let sc = vel / pk;
        for k in 0..n { v.buf[k] *= sc; }
        v.w = n;
        v.d = d0;
        v.glide_left = glide_left;
        v.glide = if glide_left > 0 { (d1 - d0) / glide_left as f32 } else { 0.0 };
        v.g_loop = g_loop;
        v.env = 1.0;
        v.rel = 1.0;
        v.age = 0;
        v.active = true;
    }
    /// Fill `out` with the groove (mono, peak about 0.5).
    pub fn render(&mut self, out: &mut [f32]) {
        let step_len = ((self.sr * 60.0 / BPM / 4.0) as u32).max(1);
        let max_age = (self.sr * 10.0) as u32;
        for o in out.iter_mut() {
            if self.until == 0 {
                self.until = step_len;
                let pos = self.step % STEPS;
                for &(at, midi, vel, kind) in RIFF.iter() {
                    if at == pos { self.trigger(midi, vel, kind, step_len); }
                }
                self.step = (self.step + 1) % STEPS;
            }
            self.until -= 1;
            let mut s = 0.0;
            for v in self.v.iter_mut().filter(|v| v.active) {
                if v.glide_left > 0 {
                    v.d += v.glide;
                    v.glide_left -= 1;
                }
                // read d samples back (linear interpolation), and one further for the two-point average
                let rd = (v.w + LEN) as f32 - v.d;
                let i0 = rd as usize;
                let fr = rd - i0 as f32;
                let a = v.buf[i0 & MASK] * (1.0 - fr) + v.buf[(i0 + 1) & MASK] * fr;
                let b = v.buf[(i0 + LEN - 1) & MASK] * (1.0 - fr) + v.buf[i0 & MASK] * fr;
                let y = 0.5 * (a + b);
                v.buf[v.w] = flush(y * v.g_loop);
                v.w = (v.w + 1) & MASK;
                s += y * v.env;
                v.env *= v.rel;
                v.age += 1;
                if v.age > max_age || v.env < 1.0e-4 { v.active = false; }
            }
            self.tone += self.tone_a * (s - self.tone);
            self.tone = flush(self.tone);
            *o = (self.tone * 0.9).clamp(-1.0, 1.0);
        }
    }
    #[cfg(test)]
    fn note_for_test(&mut self, midi: u8, vel: f32) { self.trigger(midi, vel, Note, 1); self.until = u32::MAX; }
}

#[cfg(test)]
mod tests {
    use super::super::defs::{all, Cat};
    use super::super::tests_dsp::run_pedal;
    use super::*;

    const SR: f32 = 48_000.0;

    fn riff(secs: f32) -> Vec<f32> {
        let mut b = Bass::new(SR);
        let mut v = vec![0.0; (SR * secs) as usize];
        for ch in v.chunks_mut(256) { b.render(ch); }
        v
    }
    fn peak(x: &[f32]) -> f32 { x.iter().fold(0.0, |m, v| m.max(v.abs())) }
    fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt() }
    /// Fundamental by autocorrelation over lags for `lo..hi` Hz, refined by parabolic interpolation.
    fn pitch(x: &[f32], sr: f32, lo: f32, hi: f32) -> f32 {
        let (l0, l1) = ((sr / hi) as usize, (sr / lo) as usize);
        let ac = |l: usize| -> f32 { x[..x.len() - l].iter().zip(&x[l..]).map(|(a, b)| a * b).sum() };
        let mut best = l0;
        let mut bv = f32::MIN;
        for l in l0..=l1 { let c = ac(l); if c > bv { bv = c; best = l; } }
        let (a, b, c) = (ac(best - 1), ac(best), ac(best + 1));
        let off = 0.5 * (a - c) / (a - 2.0 * b + c);
        sr / (best as f32 + off)
    }

    #[test]
    fn groove_is_audible_and_bounded() {
        let y = riff(12.0);
        assert!(y.iter().all(|v| v.is_finite()));
        let p = peak(&y);
        assert!(p > 0.15 && p <= 0.95, "peak {p}");
        assert!(rms(&y) > 0.03, "rms {}", rms(&y));
        // every bar has sound in it (no silent gaps longer than a beat)
        let beat = (SR * 60.0 / BPM) as usize;
        for (i, c) in y.chunks(beat).enumerate().take(24) { assert!(peak(c) > 0.02, "silent beat {i}"); }
    }

    #[test]
    fn restart_is_deterministic_and_the_loop_repeats() {
        let a = riff(3.0);
        let mut b = Bass::new(SR);
        let mut junk = vec![0.0; 40_000];
        b.render(&mut junk);
        b.restart();
        let mut c = vec![0.0; a.len()];
        for ch in c.chunks_mut(500) { b.render(ch); }
        assert_eq!(a, c, "a restarted bass must play the same samples");
        // the 4-bar loop is 10 s long; the second pass starts the same way (the string tail of the last note aside)
        let l = ((SR * 60.0 / BPM / 4.0) as usize) * STEPS;
        let y = riff(10.5);
        let again = &y[l + 2400..l + 14_000];
        assert!(peak(again) > 0.1);
        let f = pitch(again, SR, 35.0, 60.0);
        assert!((f / freq(28.0) - 1.0).abs() < 0.04, "the second pass starts on the low E, not {f}");
    }

    #[test]
    fn fundamental_is_where_the_note_says() {
        // E1, A1, E2, A2, E3, G3 over several rates; within 1.5 %
        for &sr in &[44_100.0f32, 48_000.0, 96_000.0, 192_000.0] {
            for &m in &[28u8, 33, 40, 45, 52, 55] {
                let mut b = Bass::new(sr);
                b.set_rate(sr);
                b.note_for_test(m, 0.8);
                let mut y = vec![0.0; (sr * 0.7) as usize];
                b.render(&mut y);
                let want = freq(m as f32);
                let got = pitch(&y[(sr * 0.1) as usize..], sr, want * 0.7, want * 1.4);
                assert!((got / want - 1.0).abs() < 0.015, "sr {sr} midi {m}: wanted {want:.2} Hz, got {got:.2}");
            }
        }
    }

    #[test]
    fn the_groove_stays_inside_e1_to_g3() {
        for &(_, m, v, k) in RIFF {
            assert!((28..=55).contains(&m), "note {m} outside E1..G3");
            assert!(v > 0.0 && v <= 1.0);
            if let Slide(to, st) = k { assert!((28..=55).contains(&to) && st > 0.0); }
        }
        assert!(RIFF.iter().any(|r| r.3 == Ghost) && RIFF.iter().any(|r| matches!(r.3, Slide(..))));
        assert!(RIFF.iter().any(|r| r.1 == 28) && RIFF.iter().any(|r| r.1 == 55));
        assert!(RIFF.iter().all(|r| r.0 < STEPS));
    }

    #[test]
    fn a_slide_moves_the_pitch() {
        let mut b = Bass::new(SR);
        b.trigger(40, 0.8, Slide(28, 3.0), (SR * 60.0 / BPM / 4.0) as u32);
        b.until = u32::MAX;
        let mut y = vec![0.0; (SR * 1.2) as usize];
        b.render(&mut y);
        // E2 is 82.4 Hz and the glide to E1 (41.2 Hz) takes 3 sixteenths (0.47 s)
        let early = pitch(&y[1500..4500], SR, 50.0, 100.0);
        let late = pitch(&y[(SR * 0.9) as usize..], SR, 35.0, 60.0);
        assert!(early > 70.0, "start {early}");
        assert!((late / freq(28.0) - 1.0).abs() < 0.03, "end {late}");
        assert!(early > late * 1.6, "the pitch did not fall: {early} then {late}");
    }

    #[test]
    fn rounder_and_lower_than_the_guitar_demo() {
        let bass = riff(10.0);
        let mut g = super::super::pluck::Pluck::new(SR);
        let mut gv = vec![0.0; (SR * 10.0) as usize];
        g.render(&mut gv);
        // a brightness measure (RMS of the first difference over RMS): the bass is far duller
        let bright = |x: &[f32]| { let d: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect(); rms(&d) / rms(x) };
        println!("brightness bass {:.4} guitar {:.4}", bright(&bass), bright(&gv));
        assert!(bright(&bass) * 2.5 < bright(&gv), "bass {} guitar {}", bright(&bass), bright(&gv));
    }

    #[test]
    fn through_amps_and_drives_stays_finite_and_unclipped() {
        let inp = riff(5.0);
        let mut tried = 0;
        for (i, d) in all().iter().enumerate() {
            if !matches!(d.cat, Cat::Amp | Cat::Drive) { continue; }
            let out = run_pedal(i, &d.defaults(), &inp, false);
            assert!(out.iter().all(|v| v.is_finite()), "{}: NaN or inf", d.name);
            let p = peak(&out);
            assert!(p < 4.0, "{}: peak {p}", d.name);
            assert!(rms(&out[out.len() / 2..]) > 0.002, "{}: dead on the bass", d.name);
            tried += 1;
        }
        assert!(tried >= 20, "only {tried} amps and drives tried");
    }
}
