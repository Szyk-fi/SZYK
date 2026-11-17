//! The temple bell, measured: level, decay, inharmonic partials, slow beating, a soft strike, silence after the decay and
//! no allocation on the audio thread. Nothing here is heard by ear; these are numbers on the rendered samples.

use super::bell::*;
use crate::apps::studio::tests::alloc_guard;

const SR: f32 = 48_000.0;

fn render(b: &mut Bell, secs: f32) -> Vec<f32> {
    let n = (secs * SR) as usize;
    let mut out = vec![0.0f32; n];
    for chunk in out.chunks_mut(512) {
        b.render_add(chunk);
    }
    out
}

fn struck(prime: f32, vel: f32, secs: f32) -> Vec<f32> {
    let mut b = Bell::new(SR);
    b.strike(prime, vel);
    render(&mut b, secs)
}

/// Amplitude of `x[from..from+len]` at `f` (Goertzel, then scaled to the sine's amplitude).
fn amp_at(x: &[f32], from: usize, len: usize, f: f32) -> f32 {
    let w = std::f32::consts::TAU * f / SR;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for v in &x[from..from + len] {
        let s = v + c * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    let p = s1 * s1 + s2 * s2 - c * s1 * s2;
    2.0 * p.max(0.0).sqrt() / len as f32
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

fn db(a: f32) -> f32 {
    20.0 * a.max(1e-12).log10()
}

const C4: f32 = 261.63;

#[test]
fn a_normal_strike_has_a_calm_peak_and_rms() {
    let x = struck(C4, GREETING_VELOCITY, 6.0);
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let r = rms(&x[..(2.0 * SR) as usize]);
    assert!(peak > 0.07 && peak < 0.22, "peak {peak}");
    assert!(r > 0.014 && r < 0.055, "rms of the first two seconds {r}");
    assert!(x.iter().all(|v| v.is_finite()));
    // a harder strike is louder and a softer one quieter
    let hard = struck(C4, 1.0, 3.0).iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let soft = struck(C4, 0.3, 3.0).iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(soft < peak && peak < hard, "{soft} < {peak} < {hard}");
    assert!(hard < 0.8, "even the hardest strike stays well inside the range ({hard})");
}

#[test]
fn it_rings_for_a_long_natural_decay_and_thins_out_to_the_hum() {
    let x = struck(C4, GREETING_VELOCITY, 30.0);
    let win = (0.25 * SR) as usize;
    let level = |t: f32| rms(&x[(t * SR) as usize..(t * SR) as usize + win]);
    let l0 = level(0.3);
    // still clearly there after 5 s, quiet by 15 s, and under -60 dB of the strike before 25 s
    assert!(db(level(5.0) / l0) > -40.0 && db(level(5.0) / l0) < -15.0, "5 s: {} dB", db(level(5.0) / l0));
    assert!(db(level(15.0) / l0) < -30.0, "15 s: {} dB", db(level(15.0) / l0));
    assert!(db(level(25.0) / l0) < -60.0, "25 s: {} dB", db(level(25.0) / l0));
    // it falls steadily, never back up
    let mut prev = f32::MAX;
    for k in 0..8 {
        let l = rms(&x[k * 2 * SR as usize..k * 2 * SR as usize + win]);
        assert!(l < prev * 1.5, "level rose at {} s", k * 2);
        prev = l;
    }
    // the upper partials go first: the nominal (2x) is gone sooner than the hum (0.5x)
    let n_early = amp_at(&x, (0.3 * SR) as usize, SR as usize, C4 * 2.0);
    let n_late = amp_at(&x, (6.0 * SR) as usize, SR as usize, C4 * 2.0);
    let h_early = amp_at(&x, (0.3 * SR) as usize, SR as usize, C4 * 0.5);
    let h_late = amp_at(&x, (6.0 * SR) as usize, SR as usize, C4 * 0.5);
    assert!(db(n_late / n_early) < db(h_late / h_early) - 3.0, "nominal {} dB, hum {} dB", db(n_late / n_early), db(h_late / h_early));
    // the nominal's decay is the designed one (T60 4.5 s: about -27 dB over 2 s, give or take the beating)
    let step = db(amp_at(&x, (2.3 * SR) as usize, SR as usize, C4 * 2.0) / n_early);
    assert!(step < -15.0 && step > -40.0, "nominal falls {step} dB in 2 s");
}

#[test]
fn the_partials_are_inharmonic_a_minor_third_not_a_major_one() {
    let x = struck(C4, GREETING_VELOCITY, 3.0);
    let at = |ratio: f32| amp_at(&x, (0.2 * SR) as usize, SR as usize, C4 * ratio);
    // the real bell partials are there ...
    for r in [0.5, 1.0, 1.183, 1.506, 2.0, 2.514] {
        assert!(db(at(r)) > -64.0, "partial {r} missing: {} dB", db(at(r)));
    }
    // ... and the harmonic ones a string or a pipe would have are not (a major third, the harmonics 3 and 5)
    assert!(db(at(1.183)) > db(at(1.26)) + 18.0, "the tierce is a minor third");
    assert!(db(at(1.506)) > db(at(1.40)) + 18.0);
    assert!(db(at(2.0)) > db(at(2.2)) + 18.0);
    assert!(db(at(1.0)) > db(at(3.0)) + 6.0, "no third harmonic standing in for the 3.011 mode");
}

#[test]
fn a_partial_beats_slowly_and_shallowly() {
    let x = struck(C4, GREETING_VELOCITY, 12.0);
    // the prime's amplitude every 0.25 s with its own decay divided out
    let win = (0.25 * SR) as usize;
    let mut a = Vec::new();
    for k in 0..40 {
        let t = k as f32 * 0.25 + 0.5;
        let raw = amp_at(&x, (t * SR) as usize, win, C4 * RATIOS[1]);
        a.push(raw / 10f32.powf(-3.0 * (t + 0.125) / T60[1]));
    }
    let (mx, mn) = a.iter().fold((0.0f32, f32::MAX), |(m, n), v| (m.max(*v), n.min(*v)));
    assert!(mx / mn > 1.4, "a beat you can find: {}", mx / mn);
    assert!(mx / mn < 4.5, "but not a tremolo: {}", mx / mn);
    // slow: one rise and fall takes seconds, so neighbouring readings are close and the direction turns only a few times
    let mut turns = 0;
    for w in a.windows(3) {
        if (w[1] - w[0]) * (w[2] - w[1]) < 0.0 && (w[1] - w[0]).abs() + (w[2] - w[1]).abs() > 0.02 * mx {
            turns += 1;
        }
    }
    assert!(turns <= 8, "{turns} turns in 10 s is a flutter, not a beat");
    // and the two modes of the prime really are `BEAT[1]` apart
    assert!(BEAT[1] > 0.2 && BEAT[1] < 0.5);
}

#[test]
fn the_strike_is_soft_no_click_and_a_gentle_swell() {
    let x = struck(C4, GREETING_VELOCITY, 2.0);
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(x[..24].iter().all(|v| v.abs() < 0.12 * peak), "the first half millisecond is nearly silent");
    let step = x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(step < 0.1 * peak, "no sample jumps (largest step {step} against peak {peak})");
    // the swell: within 6 ms the level is well under what it is at 60 ms
    let early = rms(&x[..(0.004 * SR) as usize]);
    let later = rms(&x[(0.06 * SR) as usize..(0.064 * SR) as usize]);
    assert!(early < 0.5 * later, "swell {early} -> {later}");
    // gentle low-pass: very little above 8 kHz
    let hi = amp_at(&x, 0, 8192, 9000.0);
    let lo = amp_at(&x, (0.3 * SR) as usize, 8192, C4);
    assert!(db(hi / lo) < -50.0, "{} dB at 9 kHz", db(hi / lo));
}

#[test]
fn it_ends_exactly_silent_after_the_decay_and_stays_so() {
    let mut b = Bell::new(SR);
    b.strike(C4, GREETING_VELOCITY);
    let x = render(&mut b, 40.0);
    assert!(!b.alive(), "the bell is done by 40 s");
    let from = x.iter().rposition(|v| *v != 0.0).map_or(0, |i| i + 1);
    assert!(from > (10.0 * SR) as usize && from < (30.0 * SR) as usize, "the last nonzero sample is at {} s", from as f32 / SR);
    assert!(x[from..].iter().all(|v| *v == 0.0));
    // rendering a done bell adds nothing to what is already in the buffer
    let mut buf = vec![0.25f32; 512];
    b.render_add(&mut buf);
    assert!(buf.iter().all(|v| *v == 0.25));
    // it can be struck again, and sounds again
    b.strike(C4 * 0.75, 0.5);
    assert!(b.alive());
    assert!(render(&mut b, 1.0).iter().any(|v| v.abs() > 0.005));
}

#[test]
fn kill_is_silence_at_once() {
    let mut b = Bell::new(SR);
    b.strike(C4, GREETING_VELOCITY);
    let _ = render(&mut b, 1.0);
    b.kill();
    assert!(!b.alive());
    assert!(render(&mut b, 0.5).iter().all(|v| *v == 0.0));
}

#[test]
fn it_is_the_same_bell_at_another_sample_rate() {
    let a = struck(C4, GREETING_VELOCITY, 3.0).iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let mut b = Bell::new(44_100.0);
    b.strike(C4, GREETING_VELOCITY);
    let mut y = vec![0.0f32; (3.0 * 44_100.0) as usize];
    for chunk in y.chunks_mut(441) {
        b.render_add(chunk);
    }
    let p = y.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!((p / a - 1.0).abs() < 0.08, "peak {p} at 44.1 kHz against {a} at 48 kHz");
}

#[test]
fn the_phasors_do_not_drift_over_a_long_ring() {
    // 30 s at full strength would show a runaway or a collapse of the rotating oscillators
    let x = struck(C4, 1.0, 30.0);
    assert!(x.iter().all(|v| v.is_finite() && v.abs() < 1.0));
    let early = amp_at(&x, (0.3 * SR) as usize, SR as usize, C4);
    let mid = amp_at(&x, (8.0 * SR) as usize, SR as usize, C4);
    // the prime has T60 10 s: 7.7 s later it is about -46 dB; the beating can move that a few dB either way
    assert!(db(mid / early) < -34.0 && db(mid / early) > -58.0, "{} dB", db(mid / early));
}

#[test]
fn striking_and_rendering_allocate_nothing() {
    let mut b = Bell::new(SR);
    let mut buf = vec![0.0f32; 512];
    b.strike(C4, 0.5);
    b.render_add(&mut buf);
    let ((), n) = alloc_guard::count(|| {
        for k in 0..400 {
            if k % 100 == 0 {
                b.strike(C4 * (1.0 + k as f32 / 400.0), 0.65);
            }
            buf.fill(0.0);
            b.render_add(&mut buf);
        }
        b.kill();
        b.render_add(&mut buf);
    });
    assert_eq!(n, 0, "the bell made {n} allocator calls");
}

#[test]
fn the_greeting_sits_in_the_key_of_the_shape() {
    for root in 0..12u32 {
        let n = prime_midi_for_root(root);
        assert!((55..=66).contains(&n), "root {root}: note {n}");
        assert_eq!(n % 12, root, "the prime is the root's pitch class");
    }
    assert!((midi_to_hz(69) - 440.0).abs() < 0.01);
}
