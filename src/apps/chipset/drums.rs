//! The drum kit: percussion made the way 8-bit games made it, by synthesis. A hit is a swept tone (a quantised
//! triangle or a pulse) plus a burst from the same shift register the noise channel uses, with exponential decays.
//! There is no sample data in it, anyone's or ours: every number below is a frequency, a time or a gain.
//!
//! In RAW mode the hit is also held at about 16 kHz and cut to 6 bits, which is where the crunch of a played-back
//! one-bit-per-step drum sample comes from; CLEAN keeps 8 bits and the full rate.

use super::chip::{lfsr_mean, noise_clock_of, Noise};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DrumKind {
    Kick,
    Rim,
    Snare,
    Clap,
    Kick2,
    TomLo,
    HatC,
    TomMid,
    HatP,
    TomHi,
    HatO,
    Zap,
    Burst,
    Crash,
    Blip,
    Coin,
}

/// The kit as it sits on the pads (bottom-left first) and on MIDI notes 36 to 51.
pub const KIT: [DrumKind; 16] = [
    DrumKind::Kick,
    DrumKind::Rim,
    DrumKind::Snare,
    DrumKind::Clap,
    DrumKind::Kick2,
    DrumKind::TomLo,
    DrumKind::HatC,
    DrumKind::TomMid,
    DrumKind::HatP,
    DrumKind::TomHi,
    DrumKind::HatO,
    DrumKind::Zap,
    DrumKind::Burst,
    DrumKind::Crash,
    DrumKind::Blip,
    DrumKind::Coin,
];
pub const KIT_NAMES: [&str; 16] = ["KICK", "RIM", "SNARE", "CLAP", "DEEP", "TOM LO", "HAT", "TOM MID", "HAT SH", "TOM HI", "HAT OP", "ZAP", "BURST", "CRASH", "BLIP", "COIN"];

pub fn kind_for_note(note: u8) -> DrumKind {
    KIT[(note as i32 - 36).rem_euclid(16) as usize]
}

/// The noise-channel timer index and length of the hits that a real noise channel plays (hats, crash, burst):
/// `(timer index, short mode, frames, volume)`. `None` for a hit that needs the drum engine.
pub fn noise_hit(kind: DrumKind) -> Option<(u8, bool, u8, u8)> {
    match kind {
        DrumKind::HatC => Some((2, false, 3, 12)),
        DrumKind::HatP => Some((3, true, 2, 10)),
        DrumKind::HatO => Some((2, false, 14, 11)),
        DrumKind::Burst => Some((6, false, 8, 13)),
        DrumKind::Crash => Some((1, false, 44, 13)),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Tone {
    Tri,
    Pulse(f32),
}

#[derive(Clone, Copy)]
struct Spec {
    f0: f32,
    f1: f32,
    sweep_ms: f32,
    tone_ms: f32,
    tone: f32,
    wave: Tone,
    noise: f32,
    noise_ms: f32,
    /// Noise register clock, as a timer index (0 fastest).
    timer: u8,
    short: bool,
    /// Clap: bursts of noise, 11 ms apart.
    bursts: u8,
    /// Coin and blip: a second pitch after `step_ms`.
    step_ms: f32,
}

const fn s(f0: f32, f1: f32, sweep_ms: f32, tone_ms: f32, tone: f32, wave: Tone, noise: f32, noise_ms: f32, timer: u8, short: bool) -> Spec {
    Spec { f0, f1, sweep_ms, tone_ms, tone, wave, noise, noise_ms, timer, short, bursts: 0, step_ms: 0.0 }
}

fn spec(k: DrumKind) -> Spec {
    use DrumKind::*;
    match k {
        Kick => s(165.0, 46.0, 26.0, 170.0, 1.0, Tone::Tri, 0.22, 14.0, 0, false),
        Kick2 => s(115.0, 36.0, 42.0, 280.0, 1.0, Tone::Tri, 0.14, 10.0, 1, false),
        Snare => s(215.0, 150.0, 22.0, 90.0, 0.55, Tone::Tri, 0.85, 150.0, 2, false),
        Rim => s(1500.0, 950.0, 5.0, 24.0, 0.7, Tone::Pulse(0.25), 0.25, 14.0, 1, false),
        Clap => Spec { bursts: 3, ..s(0.0, 0.0, 1.0, 1.0, 0.0, Tone::Tri, 0.9, 140.0, 2, false) },
        TomLo => s(140.0, 84.0, 70.0, 260.0, 1.0, Tone::Tri, 0.08, 20.0, 3, false),
        TomMid => s(200.0, 124.0, 60.0, 220.0, 1.0, Tone::Tri, 0.08, 20.0, 3, false),
        TomHi => s(280.0, 178.0, 50.0, 190.0, 1.0, Tone::Tri, 0.08, 20.0, 3, false),
        HatC => s(0.0, 0.0, 1.0, 1.0, 0.0, Tone::Tri, 0.6, 38.0, 1, false),
        HatP => s(0.0, 0.0, 1.0, 1.0, 0.0, Tone::Tri, 0.5, 26.0, 2, true),
        HatO => s(0.0, 0.0, 1.0, 1.0, 0.0, Tone::Tri, 0.6, 240.0, 1, false),
        Crash => s(0.0, 0.0, 1.0, 1.0, 0.0, Tone::Tri, 0.7, 950.0, 0, false),
        Burst => s(0.0, 0.0, 1.0, 1.0, 0.0, Tone::Tri, 0.8, 100.0, 4, false),
        Zap => s(3300.0, 90.0, 130.0, 330.0, 0.8, Tone::Pulse(0.25), 0.0, 1.0, 0, false),
        Blip => Spec { step_ms: 55.0, ..s(1397.0, 2093.0, 1.0, 160.0, 0.7, Tone::Pulse(0.125), 0.0, 1.0, 0, false) },
        Coin => Spec { step_ms: 70.0, ..s(988.0, 1319.0, 1.0, 420.0, 0.7, Tone::Pulse(0.5), 0.0, 1.0, 0, false) },
    }
}

/// How long the longest part of a hit lasts, in seconds (the engine frees the voice after it).
pub fn length_s(k: DrumKind) -> f32 {
    let sp = spec(k);
    (sp.tone_ms.max(sp.noise_ms) * 1.4 + if sp.bursts > 0 { 25.0 } else { 0.0 } + sp.step_ms) * 0.001
}

#[derive(Clone, Copy)]
pub struct Drum {
    pub active: bool,
    pub kind: DrumKind,
    /// Allocation stamp (the oldest is stolen first).
    pub age: u32,
    t: f32,
    ph: f32,
    noise: Noise,
    mean: f32,
    gain: f32,
    hold: f32,
    hold_ph: f32,
    spec: Spec,
}

impl Default for Drum {
    fn default() -> Drum {
        Drum { active: false, kind: DrumKind::Kick, age: 0, t: 0.0, ph: 0.0, noise: Noise::default(), mean: 0.5, gain: 0.0, hold: 0.0, hold_ph: 0.0, spec: spec(DrumKind::Kick) }
    }
}

impl Drum {
    pub fn start(&mut self, kind: DrumKind, vel: f32, age: u32) {
        let sp = spec(kind);
        self.active = true;
        self.kind = kind;
        self.age = age;
        self.t = 0.0;
        self.ph = 0.0;
        self.noise.reset(sp.short);
        self.mean = lfsr_mean(sp.short);
        self.gain = vel.clamp(0.0, 1.0);
        self.hold = 0.0;
        self.hold_ph = 0.0;
        self.spec = sp;
    }

    pub fn stop(&mut self) {
        self.active = false;
    }

    /// One sample. `clean`: CLEAN mode (8 bits, no hold). Returns about -0.5 to 0.5.
    pub fn next(&mut self, sr: f32, clean: bool) -> f32 {
        if !self.active {
            return 0.0;
        }
        let sp = self.spec;
        let t = self.t;
        let mut y = 0.0;
        let mut env_sum = 0.0;
        if sp.tone > 0.0 {
            let f = if sp.step_ms > 0.0 {
                if t * 1000.0 < sp.step_ms {
                    sp.f0
                } else {
                    sp.f1
                }
            } else {
                sp.f1 + (sp.f0 - sp.f1) * (-t * 1000.0 / sp.sweep_ms.max(0.5)).exp()
            };
            self.ph += f / sr;
            if self.ph >= 1.0 {
                self.ph -= 1.0;
            }
            let w = match sp.wave {
                Tone::Tri => {
                    // the 4-bit triangle: sixteen levels
                    let tri = 4.0 * (self.ph - 0.5).abs() - 1.0;
                    (tri * 7.5).round() / 7.5
                }
                Tone::Pulse(d) => {
                    if self.ph < d {
                        1.0 - d
                    } else {
                        -d
                    }
                }
            };
            // a step-pitched tone (coin, blip) restarts its decay at the step
            let local = if sp.step_ms > 0.0 && t * 1000.0 >= sp.step_ms { t - sp.step_ms * 0.001 } else { t };
            let e = sp.tone * (-local * 3000.0 / sp.tone_ms.max(1.0)).exp();
            y += w * e;
            env_sum += e;
        }
        if sp.noise > 0.0 {
            let clock = noise_clock_of(sp.timer as usize);
            let n = (self.noise.next(clock / sr, clean) - self.mean) * 2.0;
            let e = if sp.bursts > 0 {
                let k = ((t * 1000.0) / 11.0) as u32;
                if k < sp.bursts as u32 {
                    (-((t * 1000.0) - k as f32 * 11.0) / 2.5).exp()
                } else {
                    (-(t * 1000.0 - (sp.bursts as f32 - 1.0) * 11.0) * 3.0 / sp.noise_ms).exp()
                }
            } else {
                (-t * 3000.0 / sp.noise_ms.max(1.0)).exp()
            };
            y += n * sp.noise * e;
            env_sum += sp.noise * e;
        }
        self.t += 1.0 / sr;
        if env_sum < 0.0004 && self.t * 1000.0 > 8.0 + sp.step_ms {
            self.active = false;
        }
        y *= 0.5 * self.gain;
        if clean {
            let q = 127.0;
            (y * q).round() / q
        } else {
            self.hold_ph += 16_000.0 / sr;
            if self.hold_ph >= 1.0 {
                self.hold_ph -= 1.0;
                self.hold = (y * 31.0).round() / 31.0;
            }
            self.hold
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(k: DrumKind, clean: bool) -> Vec<f32> {
        let mut d = Drum::default();
        d.start(k, 1.0, 1);
        (0..(48_000.0 * (length_s(k) + 0.2)) as usize).map(|_| d.next(48_000.0, clean)).collect()
    }

    #[test]
    fn every_hit_sounds_is_bounded_and_ends() {
        for k in KIT {
            for clean in [true, false] {
                let y = render(k, clean);
                let peak = y.iter().fold(0.0f32, |a, x| a.max(x.abs()));
                assert!(peak > 0.05, "{k:?} is audible ({peak})");
                assert!(peak < 0.8, "{k:?} is bounded ({peak})");
                assert!(y.iter().all(|v| v.is_finite()));
                let tail = y[y.len() - 2000..].iter().fold(0.0f32, |a, x| a.max(x.abs()));
                assert!(tail < 0.002, "{k:?} ends ({tail})");
            }
        }
    }

    #[test]
    fn a_kick_falls_in_pitch_and_a_hat_is_far_brighter_than_a_kick() {
        let y = render(DrumKind::Kick, true);
        let zc = |a: &[f32]| a.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        let early = zc(&y[100..1100]);
        let late = zc(&y[4000..5000]);
        assert!(early > late, "the kick's pitch falls ({early} then {late})");
        let hat = render(DrumKind::HatC, true);
        let zh = zc(&hat[0..2000]);
        let zk = zc(&y[0..2000]);
        assert!(zh > zk * 4, "a hat is much brighter ({zh} against {zk})");
    }

    #[test]
    fn the_coin_steps_up_in_pitch() {
        let y = render(DrumKind::Coin, true);
        let zc = |a: &[f32]| a.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32;
        let a = zc(&y[200..2400]) / (2200.0 / 48_000.0);
        let b = zc(&y[4000..6200]) / (2200.0 / 48_000.0);
        assert!((a - 988.0).abs() < 60.0, "first note {a}");
        assert!((b - 1319.0).abs() < 80.0, "second note {b}");
    }

    #[test]
    fn notes_map_onto_the_kit_and_the_kit_has_sixteen_different_hits() {
        assert_eq!(kind_for_note(36), DrumKind::Kick);
        assert_eq!(kind_for_note(38), DrumKind::Snare);
        assert_eq!(kind_for_note(42), DrumKind::HatC);
        assert_eq!(kind_for_note(52), DrumKind::Kick);
        assert_eq!(kind_for_note(20), kind_for_note(36));
        let mut waves: Vec<Vec<i32>> = KIT.iter().map(|k| render(*k, true).iter().take(3000).map(|v| (v * 100.0) as i32).collect()).collect();
        waves.sort();
        waves.dedup();
        assert_eq!(waves.len(), 16);
    }
}
