use super::*;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

fn sine(hz: f32, amp: f32, n: usize) -> Vec<f32> {
    (0..n).map(|i| amp * (TAU * hz * i as f32 / SR).sin()).collect()
}

fn crossings(s: &[f32]) -> usize {
    s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
}

/// Amplitude of `x` at `hz` (a Goertzel bin).
fn bin(x: &[f32], hz: f32) -> f32 {
    let w = TAU as f64 * hz as f64 / SR as f64;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        re += *v as f64 * (w * i as f64).cos();
        im += *v as f64 * (w * i as f64).sin();
    }
    (2.0 * (re * re + im * im).sqrt() / x.len() as f64) as f32
}

#[test]
fn rng_is_deterministic_bounded_and_centred() {
    let (mut a, mut b) = (Rng::new(7), Rng::new(7));
    let v: Vec<f32> = (0..50_000).map(|_| a.bipolar()).collect();
    assert!(v.iter().zip((0..50_000).map(|_| b.bipolar())).all(|(x, y)| *x == y), "same seed, same noise");
    assert!(v.iter().all(|x| (-1.0..1.0).contains(x)));
    assert!((v.iter().sum::<f32>() / v.len() as f32).abs() < 0.02);
    let mut c = Rng::new(8);
    assert!(v.iter().zip((0..50_000).map(|_| c.bipolar())).any(|(x, y)| *x != y), "another seed, other noise");
    assert!((0..1000).all(|_| (0.0..1.0).contains(&a.unit())));
    let mut z = Rng::new(0);
    assert!((0..10).any(|_| z.next_u32() != 0), "seed 0 is not the stuck state of xorshift");
    let hits = (0..100_000).filter(|_| a.chance(0.1)).count();
    assert!((9000..11000).contains(&hits), "{hits}");
}

#[test]
fn pink_noise_has_more_low_than_high_energy_and_white_does_not() {
    let mut r = Rng::new(1);
    let mut p = Pink::default();
    let white: Vec<f32> = (0..96_000).map(|_| r.bipolar()).collect();
    let pink: Vec<f32> = white.iter().map(|w| p.tick(*w)).collect();
    let band = |x: &[f32], lo: f32| (0..8).map(|k| bin(x, lo * (1.0 + 0.07 * k as f32)).powi(2)).sum::<f32>();
    let ratio_pink = band(&pink, 100.0) / band(&pink, 6400.0);
    let ratio_white = band(&white, 100.0) / band(&white, 6400.0);
    // -3 dB per octave over six octaves is 18 dB (a factor 64) in power; the estimate is rough, so the margin is wide.
    assert!(ratio_pink > 15.0 && ratio_pink < 300.0, "pink tilt {ratio_pink}");
    assert!(ratio_white > 0.2 && ratio_white < 5.0, "white tilt {ratio_white}");
    assert!(rms(&pink) > 0.1 && rms(&pink) < 1.0, "pink level {}", rms(&pink));
}

#[test]
fn flush_removes_denormals_nans_and_infinities_only() {
    assert_eq!(flush(1.0e-30), 0.0);
    assert_eq!(flush(f32::NAN), 0.0);
    assert_eq!(flush(f32::INFINITY), 0.0);
    assert_eq!(flush(-3.0e7), 0.0);
    assert_eq!(flush(0.25), 0.25);
    assert_eq!(flush(-1.0e-10), -1.0e-10);
}

#[test]
fn the_cheap_maths_is_close_enough() {
    for i in 0..1000 {
        let t = i as f32 / 997.0 * 3.0 - 1.0;
        assert!((fast_sin(t) - (TAU * t).sin()).abs() < 0.002, "sin {t}");
    }
    for x in [0.001f32, 0.1, 0.5, 1.0, 2.0, 3.7, 100.0, 12345.0] {
        assert!((fast_ln(x) - x.ln()).abs() < 2.0e-3 + 1.0e-4 * x.ln().abs(), "ln {x}: {} {}", fast_ln(x), x.ln());
    }
    for x in [-30.0f32, -3.3, -0.5, 0.0, 0.25, 1.0, 5.5, 20.0] {
        let want = x.exp2();
        assert!((fast_exp2(x) - want).abs() <= want * 2.0e-4, "exp2 {x}");
    }
    assert!((db(-20.0) - 0.1).abs() < 0.001 && (db(0.0) - 1.0).abs() < 0.001 && db(-120.0) == 0.0);
    assert!((tanh_fast(0.5) - 0.5f32.tanh()).abs() < 0.01);
    assert_eq!(tanh_fast(10.0), 1.0);
}

#[test]
fn the_soft_clipper_is_unity_when_small_bounded_when_driven_and_the_identity_at_zero_drive() {
    assert_eq!(sat(0.3, 0.0), 0.3);
    for drive in [0.2f32, 0.5, 1.0, 2.0, 4.0, 8.0] {
        let small = sat(0.01, drive) / 0.01;
        assert!((small - 1.0).abs() < 0.35 * drive.min(3.0).max(0.2), "drive {drive}: small-signal gain {small}");
        let mut last = -10.0;
        for i in -400..=400 {
            let y = sat(i as f32 / 100.0, drive);
            assert!((drive < 1.0 || y.abs() <= 1.45) && y >= last - 1.0e-6, "drive {drive} x {} y {y}", i as f32 / 100.0);
            last = y;
        }
    }
    assert!(soft_limit(0.5) == 0.5 && soft_limit(-0.9) == -0.9);
    assert!(soft_limit(50.0) <= 1.4001 && soft_limit(-50.0) >= -1.4001 && soft_limit(f32::NAN) == 0.0 && soft_limit(f32::INFINITY) == 0.0);
}

#[test]
fn one_pole_passes_lows_and_cuts_highs() {
    let mut f = OnePole::default();
    f.set(1000.0, SR);
    let lo: Vec<f32> = sine(100.0, 0.5, 9600).iter().map(|x| f.lp(*x)).collect();
    let mut f = OnePole::default();
    f.set(1000.0, SR);
    let hi: Vec<f32> = sine(10_000.0, 0.5, 9600).iter().map(|x| f.lp(*x)).collect();
    assert!(rms(&lo[4800..]) > 0.33 && rms(&hi[4800..]) < 0.06);
    let mut f = OnePole::default();
    f.set(1000.0, SR);
    let hp: Vec<f32> = sine(100.0, 0.5, 9600).iter().map(|x| f.hp(*x)).collect();
    assert!(rms(&hp[4800..]) < 0.06);
}

fn gain_of(b: &mut Biquad, hz: f32) -> f32 {
    let x = sine(hz, 0.25, 24_000);
    let y: Vec<f32> = x.iter().map(|v| b.tick(*v)).collect();
    rms(&y[12_000..]) / rms(&x[12_000..])
}

#[test]
fn biquad_kinds_do_what_they_say() {
    let mut b = Biquad::default();
    b.set(Kind::Lp, 1000.0, 0.707, 0.0, SR);
    assert!(gain_of(&mut b, 100.0) > 0.95 && gain_of(&mut b, 8000.0) < 0.05, "low-pass");
    b.set(Kind::Hp, 1000.0, 0.707, 0.0, SR);
    assert!(gain_of(&mut b, 100.0) < 0.05 && gain_of(&mut b, 8000.0) > 0.95, "high-pass");
    b.set(Kind::Bp, 1000.0, 4.0, 0.0, SR);
    assert!(gain_of(&mut b, 1000.0) > 0.95 && gain_of(&mut b, 100.0) < 0.2 && gain_of(&mut b, 8000.0) < 0.2, "band-pass");
    b.set(Kind::Peak, 1000.0, 1.0, 9.0, SR);
    let g = gain_of(&mut b, 1000.0);
    assert!((g - 2.8).abs() < 0.2, "a 9 dB peak is x2.8, got {g}");
    assert!((gain_of(&mut b, 50.0) - 1.0).abs() < 0.05);
    b.set(Kind::LowShelf, 200.0, 0.707, 6.0, SR);
    assert!((gain_of(&mut b, 30.0) - 2.0).abs() < 0.15 && (gain_of(&mut b, 8000.0) - 1.0).abs() < 0.05, "low shelf");
    b.set(Kind::HighShelf, 4000.0, 0.707, -6.0, SR);
    assert!((gain_of(&mut b, 16000.0) - 0.5).abs() < 0.06 && (gain_of(&mut b, 100.0) - 1.0).abs() < 0.05, "high shelf");
}

#[test]
fn biquads_are_stable_for_ten_seconds_of_noise_at_extreme_settings_and_never_go_denormal() {
    for (kind, fc, q, g) in [
        (Kind::Lp, 10.0, 40.0, 0.0),
        (Kind::Lp, 30_000.0, 0.1, 0.0),
        (Kind::Hp, 20_000.0, 40.0, 0.0),
        (Kind::Bp, 5.0, 40.0, 0.0),
        (Kind::Peak, 1000.0, 40.0, 40.0),
        (Kind::LowShelf, 20.0, 0.1, -40.0),
        (Kind::HighShelf, 22_000.0, 40.0, 40.0),
        (Kind::Lp, f32::NAN, f32::NAN, f32::NAN),
    ] {
        let mut b = Biquad::default();
        b.set(kind, fc, q, g, SR);
        let mut r = Rng::new(3);
        let mut peak = 0.0f32;
        for _ in 0..480_000 {
            let y = b.tick(r.bipolar());
            assert!(y.is_finite(), "{kind:?} {fc} {q} {g}");
            peak = peak.max(y.abs());
        }
        assert!(peak < 400.0, "{kind:?} {fc} {q} {g}: peak {peak}");
        // Silence after noise: the states fall to exactly zero instead of lingering as denormals.
        for _ in 0..480_000 {
            b.tick(0.0);
        }
        for z in b.states() {
            assert!(z == 0.0 || z.abs() >= 1.0e-20, "denormal state {z}");
            assert!(!z.is_subnormal());
        }
    }
}

#[test]
fn delay_reads_whole_and_fractional_delays() {
    let mut d = DelayLine::new(1000);
    assert_eq!(d.len(), 1024);
    for i in 0..300 {
        d.write(i as f32);
    }
    assert_eq!(d.read_lin(0.0), 299.0);
    assert_eq!(d.read_lin(10.0), 289.0);
    assert!((d.read_lin(10.5) - 288.5).abs() < 1e-4);
    assert!((d.read_cubic(10.5) - 288.5).abs() < 1e-3, "cubic on a ramp is exact");
    let mut d = DelayLine::new(2048);
    for v in sine(1000.0, 0.5, 4000) {
        d.write(v);
    }
    let want = 0.5 * (TAU * 1000.0 * (3999.0 - 20.37) / SR).sin();
    assert!((d.read_cubic(20.37) - want).abs() < 2.0e-3, "cubic {} vs {want}", d.read_cubic(20.37));
    assert!((d.read_lin(20.37) - want).abs() < 2.0e-2);
    for i in 0..5000 {
        d.write(i as f32);
    }
    assert_eq!(d.read_lin(3.0), 4996.0, "wrapping past the end of the buffer");
    assert!(d.read_lin(1.0e9).is_finite() && d.read_cubic(-5.0).is_finite());
    d.clear();
    assert_eq!(d.read_cubic(7.0), 0.0);
}

#[test]
fn the_shifter_changes_pitch_by_its_ratio() {
    for ratio in [0.7f32, 0.85, 1.25, 1.5] {
        let mut s = Shifter::new();
        let y: Vec<f32> = sine(1000.0, 0.5, 48_000).iter().map(|v| s.tick(*v, ratio)).collect();
        let hz = crossings(&y[8000..]) as f32 / (y[8000..].len() as f32 / SR);
        assert!((hz / (1000.0 * ratio) - 1.0).abs() < 0.06, "ratio {ratio}: {hz} Hz");
        assert!(y.iter().all(|v| v.is_finite() && v.abs() < 1.2));
    }
    let mut s = Shifter::new();
    assert!(s.tick(0.5, f32::NAN).is_finite(), "a bad ratio is read as 1");
}

#[test]
fn the_reverser_plays_backwards() {
    let mut r = Reverser::new();
    let out: Vec<f32> = (0..40_000).map(|i| r.tick((i % 3000) as f32 / 3000.0 - 0.5)).collect();
    let (mut falling, mut rising) = (0, 0);
    for w in out[10_000..30_000].windows(2) {
        if w[1] < w[0] - 1.0e-6 {
            falling += 1;
        } else if w[1] > w[0] + 1.0e-6 {
            rising += 1;
        }
    }
    assert!(falling > rising * 5, "falling {falling}, rising {rising}");
    let mut r = Reverser::new();
    let y: Vec<f32> = sine(500.0, 0.5, 48_000).iter().map(|v| r.tick(*v)).collect();
    let hz = crossings(&y[10_000..]) as f32 / (y[10_000..].len() as f32 / SR);
    assert!((hz / 500.0 - 1.0).abs() < 0.08, "a tone keeps its pitch backwards: {hz}");
}

#[test]
fn the_crusher_really_quantizes_and_holds() {
    let x = sine(220.0, 1.0, 48_000);
    for bits in [2.0f32, 4.0, 8.0] {
        let mut c = Crusher::default();
        let y: Vec<f32> = x.iter().map(|v| c.tick(*v, bits, 1.0)).collect();
        let mut seen: Vec<i32> = y.iter().map(|v| (v * 1.0e5).round() as i32).collect();
        seen.sort_unstable();
        seen.dedup();
        let max = (2.0f32.powf(bits) + 1.0) as usize;
        assert!(seen.len() <= max && seen.len() >= max / 2, "{bits} bits: {} distinct levels (at most {max})", seen.len());
    }
    let mut c = Crusher::default();
    let y: Vec<f32> = x.iter().map(|v| c.tick(*v, 16.0, 0.25)).collect();
    let changes = y.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(changes < x.len() / 4 + 8, "a quarter rate changes at most every fourth sample: {changes}");
    let mut c = Crusher::default();
    assert!(x.iter().all(|v| c.tick(*v, 16.0, 1.0) == *v), "everything off is bit-exact");
    let mut c = Crusher::default();
    assert!((0..100).all(|_| c.tick(9.0, 8.0, 1.0).abs() <= 1.0));
}

#[test]
fn the_follower_follows() {
    let mut f = Follower::default();
    let (a, r) = (coef(0.005, SR), coef(0.3, SR));
    for v in sine(200.0, 0.5, 24_000) {
        f.tick(v, a, r);
    }
    assert!((f.env - 0.5).abs() < 0.05, "{}", f.env);
    for _ in 0..96_000 {
        f.tick(0.0, a, r);
    }
    assert!(f.env < 0.001 && !f.env.is_subnormal());
}

#[test]
fn the_compander_evens_out_loud_and_quiet_and_is_off_at_zero() {
    let (a, r) = (coef(0.005, SR), coef(0.1, SR));
    let level = |amp: f32, amount: f32| {
        let mut c = Compander::default();
        let y: Vec<f32> = sine(300.0, amp, 48_000).iter().map(|v| c.tick(*v, amount, a, r)).collect();
        rms(&y[24_000..])
    };
    let (quiet, loud) = (level(0.02, 0.8), level(0.8, 0.8));
    let (q0, l0) = (level(0.02, 0.0), level(0.8, 0.0));
    assert!(loud / quiet < 0.5 * (l0 / q0), "the range shrinks: {} vs {}", loud / quiet, l0 / q0);
    assert!(quiet > q0 * 1.5 && loud < l0, "quiet comes up, loud comes down");
    let mut c = Compander::default();
    assert!((0..1000).all(|i| c.tick(i as f32 * 0.001, 0.0, a, r) == i as f32 * 0.001));
    let mut c = Compander::default();
    let mut r2 = Rng::new(5);
    assert!((0..100_000).all(|_| c.tick(r2.bipolar() * 4.0, 1.0, a, r).abs() < 30.0));
}

fn count_clicks(rate: f32, pops: f32, secs: f32, seed: u32) -> (usize, u32) {
    let mut c = Crackle::default();
    let mut r = Rng::new(seed);
    let mut over = 0;
    let mut was = false;
    for _ in 0..(secs * SR) as usize {
        let y = c.tick(&mut r, rate, pops, 0.2, SR);
        assert!(y.is_finite() && y.abs() < 2.0);
        let now = y.abs() > 0.03;
        if now && !was {
            over += 1;
        }
        was = now;
    }
    (over, c.events)
}

#[test]
fn crackle_density_grows_with_its_parameter_and_matches_the_rate() {
    let mut last = 0;
    for rate in [0.0f32, 5.0, 20.0, 80.0, 300.0] {
        let (heard, events) = count_clicks(rate, 0.0, 10.0, 11);
        assert!(heard >= last, "rate {rate}: {heard} < {last}");
        last = heard;
        let want = rate * 10.0;
        assert!((events as f32 - want).abs() <= want * 0.2 + 3.0, "rate {rate}: {events} events, wanted about {want}");
    }
    assert_eq!(count_clicks(0.0, 0.0, 2.0, 1).0, 0, "no rate, no clicks");
    let (_, e) = count_clicks(0.0, 4.0, 10.0, 3);
    assert!((20..70).contains(&(e as usize)), "{e} pops");
    assert_eq!(count_clicks(40.0, 2.0, 3.0, 9), count_clicks(40.0, 2.0, 3.0, 9), "the same seed gives the same clicks");
}

#[test]
fn dropouts_dip_the_gain_at_their_rate_and_leave_it_alone_at_zero() {
    let mut d = Dropout::default();
    let mut r = Rng::new(2);
    assert!((0..48_000).all(|_| d.tick(&mut r, 0.0, 1.0, 30.0, SR) == 1.0));
    let mut d = Dropout::default();
    let (mut dipped, mut min) = (0usize, 1.0f32);
    for _ in 0..(20.0 * SR) as usize {
        let g = d.tick(&mut r, 2.0, 0.9, 30.0, SR);
        assert!((0.0..=1.0001).contains(&g));
        min = min.min(g);
        if g < 0.9 {
            dipped += 1;
        }
    }
    assert!((25..60).contains(&(d.events as usize)), "{} dropouts in 20 s at 2 a second", d.events);
    assert!(min < 0.35, "deep enough: {min}");
    let share = dipped as f32 / (20.0 * SR);
    assert!((0.02..0.2).contains(&share), "share of time dipped {share}");
}

#[test]
fn wander_stays_in_range_and_really_wanders() {
    let mut w = Wander::default();
    let mut r = Rng::new(4);
    let v: Vec<f32> = (0..480_000).map(|_| w.tick(&mut r, 2.0, SR)).collect();
    assert!(v.iter().all(|x| x.abs() <= 1.0));
    assert!(rms(&v) > 0.1, "it moves: {}", rms(&v));
    assert!(v.windows(2).all(|p| (p[1] - p[0]).abs() < 0.01), "and smoothly");
}

fn wobble(wow: f32, flutter: f32) -> f32 {
    // A 1 kHz tone through a delay whose length follows the modulator; the spread of the tone's frequency, from the
    // zero-crossing count of each 50 ms stretch.
    let mut m = WowFlutter::default();
    let mut r = Rng::new(6);
    let mut line = DelayLine::new(8192);
    let mut y = Vec::with_capacity(240_000);
    for v in sine(1000.0, 0.5, 240_000) {
        line.write(v);
        let off = m.tick(&mut r, wow, 1.5, flutter, 9.0, 0.0, SR);
        y.push(line.read_cubic(100.0 + off));
    }
    let rates: Vec<f32> = y[24_000..].chunks(2400).filter(|c| c.len() == 2400).map(|c| crossings(c) as f32 / 0.05).collect();
    let mean = rates.iter().sum::<f32>() / rates.len() as f32;
    (rates.iter().map(|r| (r - mean).powi(2)).sum::<f32>() / rates.len() as f32).sqrt()
}

#[test]
fn wow_and_flutter_really_modulate_pitch() {
    let still = wobble(0.0, 0.0);
    let wow = wobble(0.01, 0.0);
    let flutter = wobble(0.0, 0.01);
    let both = wobble(0.02, 0.02);
    assert!(still < 6.0, "no modulation, no spread: {still} Hz");
    assert!(wow > 5.0 * still.max(1.0), "wow spread {wow} Hz against {still}");
    assert!(flutter > 2.0 * still.max(1.0), "flutter spread {flutter} Hz");
    assert!(both > wow, "more depth, more spread: {both} vs {wow}");
    // 1 % peak deviation of 1000 Hz is 10 Hz; the std of a sine is peak over root two; a window averages a little.
    assert!(wow > 3.0 && wow < 12.0, "{wow}");
}

#[test]
fn the_pulse_register_is_one_bit_noise_and_stays_alive() {
    let mut l = Lfsr::default();
    let v: Vec<f32> = (0..100_000).map(|_| l.tick(4000.0, SR)).collect();
    assert!(v.iter().all(|x| *x == 1.0 || *x == -1.0));
    let ones = v.iter().filter(|x| **x > 0.0).count() as f32 / v.len() as f32;
    assert!((0.3..0.7).contains(&ones), "{ones}");
    let steps = v.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(steps > 800, "it changes: {steps}");
}
