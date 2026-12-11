//! Key lock: change a deck's tempo without changing its pitch.
//!
//! This is WSOLA (waveform-similarity overlap-add), a time-domain time stretcher. The deck plays Hann-windowed
//! grains of the track at the *original* speed, so pitch is untouched, and starts a new grain every HOP output
//! frames at wherever the playhead has got to at the *new* tempo. Each new grain is nudged by up to +-SEARCH
//! source frames to the offset whose waveform best continues the previous grain, which is what keeps drums and
//! sustained notes from flanging at the joins. It is good for the +-8..16 % tempo moves DJs make; at extreme
//! ratios it shows the usual WSOLA smearing of transients.
//!
//! Real-time: no allocation, no locks, a bounded amount of arithmetic per frame (the correlation search runs
//! once per grain, SEARCH/2+1 candidates x CORR taps).

pub const HOP: usize = 1024;
const GRAIN: usize = HOP * 2;
const SEARCH: i64 = 384;
const CORR: usize = 128;
const CORR_STRIDE: f64 = 4.0;

#[derive(Clone, Copy)]
struct Grain { start: f64, age: usize, live: bool }

#[derive(Clone)]
pub struct KeyLock { grains: [Grain; 2], phase: usize, next: usize, window: Vec<f32> }

impl Default for KeyLock {
    fn default() -> Self {
        let window = (0..GRAIN).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / GRAIN as f32).cos()).collect();
        Self { grains: [Grain { start: 0., age: 0, live: false }; 2], phase: 0, next: 0, window }
    }
}

impl KeyLock {
    pub fn reset(&mut self) { self.grains = [Grain { start: 0., age: 0, live: false }; 2]; self.phase = 0; self.next = 0; }

    /// One output frame. `target` is where the playhead is in source frames, `sstep` the source frames per output
    /// frame at original speed (source rate / output rate), `read` returns the (already stem-corrected) stereo
    /// sample at a fractional source position.
    pub fn frame(&mut self, target: f64, sstep: f64, read: &mut impl FnMut(f64) -> [f32; 2]) -> [f32; 2] {
        if self.phase == 0 {
            let start = match self.grains[1 - self.next].live {
                // The previous grain, had it kept going, would next play from here; find the offset that matches it.
                true => {
                    let prev = self.grains[1 - self.next];
                    let want = prev.start + HOP as f64 * sstep;
                    let mono = |p: f64, read: &mut dyn FnMut(f64) -> [f32; 2]| { let s = read(p); s[0] + s[1] };
                    let mut reference = [0f32; CORR];
                    for (t, r) in reference.iter_mut().enumerate() { *r = mono(want + t as f64 * CORR_STRIDE * sstep, read); }
                    let rn: f32 = reference.iter().map(|x| x * x).sum::<f32>().max(1e-9);
                    let (mut best, mut best_score) = (0i64, f32::MIN);
                    let mut d = -SEARCH;
                    while d <= SEARCH {
                        let (mut dot, mut en) = (0f32, 1e-9f32);
                        for (t, r) in reference.iter().enumerate() { let c = mono(target + d as f64 + t as f64 * CORR_STRIDE * sstep, read); dot += r * c; en += c * c; }
                        let score = dot / (en * rn).sqrt();
                        if score > best_score { best_score = score; best = d; }
                        d += 8;
                    }
                    // Refine around the coarse winner.
                    let mut d = best - 7;
                    while d <= best + 7 {
                        let (mut dot, mut en) = (0f32, 1e-9f32);
                        for (t, r) in reference.iter().enumerate() { let c = mono(target + d as f64 + t as f64 * CORR_STRIDE * sstep, read); dot += r * c; en += c * c; }
                        let score = dot / (en * rn).sqrt();
                        if score > best_score { best_score = score; best = d; }
                        d += 1;
                    }
                    (target + best as f64).max(0.)
                }
                false => target,
            };
            self.grains[self.next] = Grain { start, age: 0, live: true };
            self.next = 1 - self.next;
        }
        let mut out = [0f32; 2];
        for g in self.grains.iter_mut().filter(|g| g.live) {
            let s = read(g.start + g.age as f64 * sstep);
            let w = self.window[g.age];
            out[0] += s[0] * w; out[1] += s[1] * w;
            g.age += 1;
            if g.age >= GRAIN { g.live = false; }
        }
        self.phase = (self.phase + 1) % HOP;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn zero_crossings_per_second(x: &[f32], sr: f32) -> f32 {
        let n = x.windows(2).filter(|w| w[0] <= 0. && w[1] > 0.).count();
        n as f32 / (x.len() as f32 / sr)
    }
    #[test]
    fn tempo_up_keeps_the_pitch() {
        let sr = 48000.;
        let f = 440.;
        let src: Vec<f32> = (0..(sr as usize * 6)).map(|i| (std::f32::consts::TAU * f * i as f32 / sr).sin()).collect();
        let mut read = |p: f64| { let i = p.max(0.) as usize; let fr = (p - i as f64) as f32; let a = src[i.min(src.len() - 1)]; let b = src[(i + 1).min(src.len() - 1)]; let v = a + (b - a) * fr; [v, v] };
        let rate = 1.25;
        let mut kl = KeyLock::default();
        let mut pos = 20000.0f64;
        let mut out = vec![];
        for _ in 0..(sr as usize * 2) { let s = kl.frame(pos, 1.0, &mut read); out.push(s[0]); pos += rate; }
        let tail = &out[HOP * 4..];
        let hz = zero_crossings_per_second(tail, sr);
        assert!((hz - 440.).abs() < 12., "pitch should stay at 440 Hz, got {hz}");
        // Plain resampling at 1.25x would give 550 Hz; make sure we are nowhere near it.
        assert!(hz < 480.);
        let peak = tail.iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.8 && peak < 1.2, "overlap-add should keep unit level, peak {peak}");
    }
}
