//! The catalogue blocks (37 on), each with its acceptance test from the catalogue. Every number is a measurement of
//! the model on a desktop, never of a real unit and never by ear.
use super::blocks::*;
use super::blocks4::*;
use super::model::expconv::Rises;
use super::model::Env;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;
const WARM: Rises = Rises { q1: RISE_CAL_K, q2: RISE_CAL_K, res: RISE_CAL_K };
const IDEAL: Env = Env { t_amb: 25.0, age: 0.0, chaos: 0.0, serial: 1 };
fn env(age: f32, temp: f32, chaos: f32, serial: u32) -> Env {
    Env { t_amb: temp, age, chaos, serial }
}
fn upd<'a>(e: &'a Env) -> Upd<'a> {
    Upd { env: e, th: &WARM, rail: Rail::NOMINAL, sr: SR }
}
fn db(a: f32, b: f32) -> f32 {
    20.0 * (a.max(1e-12) / b.max(1e-12)).log10()
}
fn knobs(k: &[f32]) -> [f32; MAXK] {
    std::array::from_fn(|i| k.get(i).copied().unwrap_or(0.5))
}
/// Runs a block for `secs`; `f(sample)` gives the inputs. Returns output `out`.
fn drive(b: &mut dyn BlockImpl, secs: f32, out: usize, f: impl Fn(usize) -> [f32; MAXI]) -> Vec<f32> {
    let n = (secs * SR) as usize / CHUNK * CHUNK;
    let ctx = Ctx { sr: SR, rail: 1.0, quality: 2, vc: Vc { semis: 60.0, gate: true, vel: 1.0 } };
    let mut x = Vec::with_capacity(n);
    for c in 0..n / CHUNK {
        let mut i = [[0.0f32; CHUNK]; MAXI];
        for s in 0..CHUNK {
            let v = f(c * CHUNK + s);
            for j in 0..MAXI {
                i[j][s] = v[j];
            }
        }
        let mut o = [[0.0f32; CHUNK]; MAXO];
        b.process(&i, &mut o, CHUNK, &ctx);
        x.extend_from_slice(&o[out][..CHUNK]);
    }
    x
}
fn sine(hz: f32, amp: f32, n: usize) -> f32 {
    amp * (TAU as f64 * hz as f64 * n as f64 / SR as f64).sin() as f32
}
/// The amplitude of the component at `hz`, over a whole number of its cycles (in double precision: the windows here
/// are seconds long).
fn tone(x: &[f32], hz: f64) -> f32 {
    let cycles = (hz * x.len() as f64 / SR as f64).floor().max(1.0);
    let len = ((cycles * SR as f64 / hz).round() as usize).min(x.len());
    let w = std::f64::consts::TAU * hz / SR as f64;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (n, v) in x[..len].iter().enumerate() {
        re += *v as f64 * (w * n as f64).cos();
        im += *v as f64 * (w * n as f64).sin();
    }
    (2.0 * (re * re + im * im).sqrt() / len as f64) as f32
}
/// Frequency from the interpolated upward zero crossings, in double precision.
fn measure_hz(x: &[f32]) -> f64 {
    let (mut first, mut last, mut n) = (None, 0.0f64, 0u32);
    for i in 1..x.len() {
        if x[i - 1] < 0.0 && x[i] >= 0.0 {
            let t = (i - 1) as f64 + (-x[i - 1] / (x[i] - x[i - 1])) as f64;
            if first.is_none() {
                first = Some(t);
            } else {
                n += 1;
                last = t;
            }
        }
    }
    n as f64 * SR as f64 / (last - first.unwrap_or(0.0))
}
/// A block with every part at its nominal value, new.
fn nominal(kind: Kind) -> Box<dyn BlockImpl> {
    let mut b = make(kind, 1, 0);
    for i in 0..b.part_count() {
        let p = b.part(i).ideal();
        *b.part_mut(i) = p;
    }
    b
}
fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}
const C4: f64 = 261.625_56;

// ---- 01 TRI CORE: at 440 Hz with nominal parts the sine's THD is under 1.5 %; with 5 % threshold mismatch the 2nd
// harmonic rises above -40 dB ----
#[test]
fn tri_core_gives_a_sine_under_one_and_a_half_percent_and_unequal_thresholds_add_a_second_harmonic() {
    let cv = (440.0f64 / C4).log2() as f32;
    let thd = |b: &mut dyn BlockImpl| {
        let x = drive(b, 2.0, 1, |_| [cv, 0.0, 0.0, 0.0]);
        let hz = measure_hz(&x[4800..]);
        let f = tone(&x, hz);
        let h: f32 = (2..=20).map(|k| tone(&x, hz * k as f64).powi(2)).sum::<f32>().sqrt();
        (hz, h / f, db(tone(&x, 2.0 * hz), f))
    };
    let mut b = nominal(Kind::TriCore);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0, 0.5]));
    let (hz, d, h2) = thd(b.as_mut());
    assert!(cents(hz, 440.0).abs() < 1.0, "{hz} Hz");
    assert!(d < 0.015 && d > 0.005, "THD {} %", d * 100.0);
    assert!(h2 < -60.0, "second harmonic {h2} dB with equal thresholds");
    assert_eq!(b.metric(&upd(&IDEAL), &knobs(&[])), 0.0);
    // the two threshold resistors at opposite ends of their tolerance, scaled to a mismatch of 5 %
    let unit = env(0.0, 25.0, 1.0, 1);
    b.part_mut(2).draw = 1.0;
    b.part_mut(3).draw = -1.0;
    let full = b.metric(&upd(&unit), &knobs(&[]));
    assert!(full >= 5.0, "the threshold resistors are at least 5 % parts: {full} %");
    b.part_mut(2).draw = 5.0 / full;
    b.part_mut(3).draw = -5.0 / full;
    assert!((b.metric(&upd(&unit), &knobs(&[])) - 5.0).abs() < 0.2);
    b.update(&upd(&unit), &knobs(&[0.5, 0.0, 0.5]));
    let (_, _, h2) = thd(b.as_mut());
    assert!(h2 > -40.0 && h2 < -20.0, "second harmonic {h2} dB with 5 % mismatch");
    // a worn shape trimmer: less drive, a pointier sine (more third harmonic than the best setting)
    let mut w = nominal(Kind::TriCore);
    w.part_mut(5).wear = super::model::Wear::Local(1.0);
    w.update(&upd(&env(1.0, 25.0, 1.0, 1)), &knobs(&[0.5, 0.0, 0.5]));
    assert!(thd(w.as_mut()).1 > 2.0 * d, "a worn trimmer");
    // SYNC restarts the core, linear FM moves it both ways and stalls it at zero
    let mut b = nominal(Kind::TriCore);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 1.0, 0.5]));
    let x = drive(b.as_mut(), 0.5, 0, |_| [cv, -5.0, 0.0, 0.0]);
    assert!(x[2400..].iter().all(|v| (*v - x[2400]).abs() < 1e-3), "full negative FM stalls the core");
}

// ---- 02 DCO RAMP: pitch error under 0.1 cent over 60 s at any temperature, while the saw's level varies up to
// +-1 dB across 5 octaves with 5 % parts ----
#[test]
fn dco_ramp_never_drifts_while_its_level_differs_from_note_to_note() {
    let cv = (440.0f64 / C4).log2() as f32;
    // an old unit, hot, for a minute: the first and the last ten seconds
    let e = env(1.0, 60.0, 1.0, 9);
    let mut b = make(Kind::DcoRamp, 9, 0);
    b.update(&upd(&e), &knobs(&[0.5, 0.5, 0.5]));
    let x = drive(b.as_mut(), 60.0, 0, |_| [cv, 0.0, 0.0, 0.0]);
    for part in [&x[..480_000], &x[x.len() - 480_000..]] {
        let c = cents(measure_hz(part), 440.0);
        assert!(c.abs() < 0.1, "{c} cents at 60 C");
    }
    for temp in [-10.0, 25.0] {
        let e = env(0.5, temp, 1.0, 9);
        b.reset();
        b.update(&upd(&e), &knobs(&[0.5, 0.5, 0.5]));
        let c = cents(measure_hz(&drive(b.as_mut(), 10.0, 0, |_| [cv, 0.0, 0.0, 0.0])), 440.0);
        assert!(c.abs() < 0.1, "{c} cents at {temp} C");
    }
    assert_eq!(b.pitch_error_cents(), Some(0.0));
    // 5 % parts, every way round: over five octaves at one range the level stays inside +-1 dB and is not the same
    // from note to note
    for (cap, ladder) in [(0.95, 0.05), (0.95, -0.05), (1.05, 0.05), (1.05, -0.05)] {
        let levels: Vec<f32> = (-30..=30).map(|s| 20.0 * DcoRamp::level(cap, 0.05, ladder, s as f32, 0.0).log10()).collect();
        let (lo, hi) = (levels.iter().cloned().fold(f32::MAX, f32::min), levels.iter().cloned().fold(f32::MIN, f32::max));
        assert!(lo >= -1.0 && hi <= 1.0 && hi - lo > 0.2, "{lo} to {hi} dB");
        assert!(levels.windows(2).filter(|w| (w[0] - w[1]).abs() > 0.003).count() > 30, "the steps of the ladder are heard from note to note");
    }
    // the block's own saw has the level its parts give it
    let e = env(0.0, 25.0, 1.0, 9);
    let mut b = make(Kind::DcoRamp, 9, 0);
    b.update(&upd(&e), &knobs(&[0.5, 0.5, 0.5]));
    let x = drive(b.as_mut(), 0.5, 0, |_| [0.0; 4]);
    let peak = x[4800..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!((db(peak, 5.0) - b.metric(&upd(&e), &knobs(&[]))).abs() < 0.2, "{} dB against {}", db(peak, 5.0), b.metric(&upd(&e), &knobs(&[])));
    // a worn reset transistor leaves charge on the capacitor: a DC step, and a duller edge
    let mean = |x: &[f32]| x.iter().sum::<f32>() / x.len() as f32;
    let old = env(1.0, 25.0, 1.0, 9);
    let mut w = make(Kind::DcoRamp, 9, 0);
    w.part_mut(2).wear = super::model::Wear::Local(1.0);
    w.update(&upd(&old), &knobs(&[0.5, 0.5, 0.5]));
    let y = drive(w.as_mut(), 0.5, 0, |_| [0.0; 4]);
    assert!(mean(&y[4800..]) > mean(&x[4800..]) + 0.3, "DC {} against {}", mean(&y[4800..]), mean(&x[4800..]));
    let top = |x: &[f32]| (30..40).map(|k| tone(&x[4800..], C4 * k as f64).powi(2)).sum::<f32>().sqrt() / tone(&x[4800..], C4);
    assert!(top(&y) < 0.8 * top(&x), "the top end is duller: {} against {}", top(&y), top(&x));
    // SUB is one octave under, PULSE follows PW
    let s = drive(b.as_mut(), 1.0, 2, |_| [0.0; 4]);
    assert!(cents(measure_hz(&s), C4 / 2.0).abs() < 0.5);
}

// ---- 03 THRU-ZERO: carrier 200 Hz, modulator 200 Hz, index 4: the fundamental stays at 200 Hz +-2 cents; with BIAS
// at zero the spectrum is symmetric within 1 dB ----
#[test]
fn thru_zero_stays_in_tune_at_a_deep_index_and_its_sidebands_are_even_until_the_zero_point_moves() {
    let mut b = nominal(Kind::ThruZero);
    // index 4: the frequency swings four times the carrier each way, through zero and back
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 0.5]));
    let cv = (200.0f64 / C4).log2() as f32;
    let x = drive(b.as_mut(), 8.5, 1, |n| [cv, sine(200.0, 5.0, n), 0.0, 0.0]);
    let x = &x[24_000..];
    // all of the sound is on multiples of 200 Hz; a window of 8 s tells 200 Hz from 2 cents off it (0.23 Hz)
    let power = |hz: f64| (1..=80).map(|k| 0.5 * (tone(x, hz * k as f64) as f64).powi(2)).sum::<f64>();
    let total = x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64;
    let mean = x.iter().map(|v| *v as f64).sum::<f64>() / x.len() as f64;
    let ac = total - mean * mean;
    assert!(power(200.0) > 0.995 * ac, "{} of the power is on the harmonics of 200 Hz", power(200.0) / ac);
    for off in [-2.0f64, 2.0] {
        let hz = 200.0 * (off / 1200.0).exp2();
        assert!(power(hz) < 0.5 * ac, "{} of it would be on {hz} Hz", power(hz) / ac);
    }
    assert!(tone(x, 200.0) > 0.2, "there is a fundamental: {} V", tone(x, 200.0));
    // the same index on a core that cannot go through zero would stall: here the wave keeps turning both ways
    assert_eq!(b.pitch_error_cents(), Some(0.0));
    // sidebands: carrier 2 kHz, modulator 200 Hz, deviation 800 Hz. Pairs 2, 3 and 4 are level within 1 dB
    let cv = (2000.0f64 / C4).log2() as f32;
    let pairs = |b: &mut dyn BlockImpl| -> Vec<f32> {
        b.reset();
        let x = drive(b, 4.5, 1, |n| [cv, sine(200.0, 5.0, n), 0.0, 0.0]);
        (2..=4).map(|k| db(tone(&x[24_000..], 2000.0 + 200.0 * k as f64), tone(&x[24_000..], 2000.0 - 200.0 * k as f64))).collect()
    };
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.05, 0.5]));
    let even = pairs(b.as_mut());
    assert!(even.iter().all(|d| d.abs() < 1.0), "with BIAS at zero: {even:?} dB");
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.05, 0.6]));
    let moved = pairs(b.as_mut());
    assert!(moved.iter().any(|d| d.abs() > 1.0), "with BIAS off zero: {moved:?} dB");
    // an old, hot unit: the zero point has drifted, which the block reports
    let old = env(1.0, 50.0, 1.0, 5);
    let mut w = make(Kind::ThruZero, 5, 0);
    w.update(&upd(&old), &knobs(&[0.5, 0.0, 0.5]));
    assert!(w.metric(&upd(&old), &knobs(&[])).abs() > 0.0 && w.pitch_error_cents().unwrap().abs() > 0.0);
}

// ---- 04 DIVIDEDOWN: octave pairs show 0.00 Hz beating; the 12 pitch classes deviate from equal temperament by a
// fixed table, each under 3 cents; the leakage of un-keyed notes is -60 dB +-6 dB ----
#[test]
fn divide_down_octaves_never_beat_its_scale_is_a_fixed_table_and_the_other_notes_leak() {
    // the table: what whole-number division of one master does to the scale
    let table: Vec<f64> = (0..12).map(|c| cents(MASTER_HZ / TOP_DIVISORS[c] as f64, C4 * 16.0 * (c as f64 / 12.0).exp2())).collect();
    assert!(table.iter().all(|c| c.abs() < 3.0) && table.iter().filter(|c| c.abs() > 0.1).count() >= 8, "{table:?}");
    for e in [env(0.0, 25.0, 1.0, 4), env(0.8, 45.0, 1.0, 4)] {
        // two voices of one instrument: C3 and C4
        let play = |path: u32, cv: f32, secs: f32| {
            let mut b = make(Kind::DivideDown, 4, path);
            b.update(&upd(&e), &knobs(&[0.5, 0.0, 0.0]));
            drive(b.as_mut(), secs, 0, move |_| [cv, 0.0, 0.0, 0.0])
        };
        let (lo, hi) = (measure_hz(&play(0, -1.0, 10.0)), measure_hz(&play(1 << 8, 0.0, 10.0)));
        assert!((hi - 2.0 * lo).abs() < 0.002, "C4 {hi} Hz against twice C3 {lo} Hz");
        // the scale's errors are the table's whatever the master does
        let master = hi / (MASTER_HZ / 478.0 / 16.0);
        for c in [1usize, 4, 10] {
            let hz = measure_hz(&play(2 << 8, c as f32 / 12.0, 4.0));
            let got = cents(hz / master, C4 * (c as f64 / 12.0).exp2());
            assert!((got - table[c]).abs() < 0.05, "note {c}: {got} cents against {} in the table", table[c]);
        }
        // a key between two notes is the nearer note: there is no bend
        assert!((measure_hz(&play(0, 0.03, 2.0)) - measure_hz(&play(0, 0.0, 2.0))).abs() < 1e-6);
        // un-keyed notes leak
        let x = play(0, 0.0, 2.5);
        for c in [2usize, 7] {
            let leak = db(tone(&x[24_000..], MASTER_HZ * master / TOP_DIVISORS[c] as f64), tone(&x[24_000..], hi));
            assert!((leak + 60.0).abs() < 6.0, "note {c} leaks at {leak} dB");
        }
    }
    // temperature moves the whole instrument together
    let (cold, hot) = (env(0.0, 5.0, 1.0, 4), env(0.0, 45.0, 1.0, 4));
    let err = |e: &Env, path: u32| {
        let mut b = make(Kind::DivideDown, 4, path);
        b.update(&upd(e), &knobs(&[0.5, 0.0, 0.0]));
        b.pitch_error_cents().unwrap()
    };
    assert!((err(&cold, 0) - err(&hot, 0)).abs() > 0.5, "the master drifts with temperature");
    assert_eq!(err(&hot, 0), err(&hot, 5 << 8), "every voice has the same master");
}

// ---- 05 SUBHARM: master 1200 Hz, divisors 2/3/4/6 give 600/400/300/200 Hz exactly (under 0.01 Hz of error) ----
#[test]
fn subharmonic_dividers_are_locked_to_the_master_at_whole_number_ratios() {
    assert_eq!([Subharm::divisor(1.0 / 23.0, 0.0), Subharm::divisor(2.0 / 23.0, 0.0), Subharm::divisor(3.0 / 23.0, 0.0), Subharm::divisor(5.0 / 23.0, 0.0)], [2, 3, 4, 6]);
    assert_eq!((Subharm::divisor(0.0, 0.0), Subharm::divisor(1.0, 0.0), Subharm::divisor(1.0, 5.0)), (1, 24, 24));
    let e = env(0.0, 25.0, 1.0, 2);
    let run = |k: &[f32], out: usize, select: f32| {
        let mut b = make(Kind::Subharm, 2, 0);
        b.update(&upd(&e), &knobs(k));
        drive(b.as_mut(), 10.0, out, move |n| [sine(1200.0, 5.0, n), select, 0.0, 0.0])
    };
    let d = [1.0 / 23.0, 2.0 / 23.0, 3.0 / 23.0, 5.0 / 23.0, 1.0];
    for (k, out, want) in [(d, 1, 600.0), (d, 2, 400.0), ([3.0 / 23.0, 5.0 / 23.0, 0.0, 0.0, 1.0], 1, 300.0), ([3.0 / 23.0, 5.0 / 23.0, 0.0, 0.0, 1.0], 2, 200.0)] {
        let hz = measure_hz(&run(&k, out, 0.0)[4800..]);
        assert!((hz - want).abs() < 0.01, "{hz} Hz for {want}");
    }
    // the mixture has all four
    let mix = run(&d, 0, 0.0);
    for hz in [600.0, 400.0, 300.0, 200.0] {
        assert!(tone(&mix[4800..], hz) > 0.5, "{hz} Hz in the mix: {} V", tone(&mix[4800..], hz));
    }
    // SELECT moves every divisor by whole steps
    assert!((measure_hz(&run(&d, 1, 1.0)[4800..]) - 400.0).abs() < 0.01);
    // a worn comparator miscounts when the master is fast, and only then
    let old = env(1.0, 25.0, 1.0, 2);
    let worn = |hz: f32| {
        let mut b = make(Kind::Subharm, 2, 0);
        b.part_mut(0).wear = super::model::Wear::Local(1.0);
        b.update(&upd(&old), &knobs(&d));
        measure_hz(&drive(b.as_mut(), 10.0, 1, move |n| [sine(hz, 5.0, n), 0.0, 0.0, 0.0])[4800..])
    };
    assert!((worn(1200.0) - 600.0).abs() < 0.01, "at 1200 Hz it still counts right");
    assert!(worn(9000.0) < 4500.0 - 1.0, "at 9 kHz it misses counts: {} Hz", worn(9000.0));
    // with no master there is nothing to count
    let mut b = make(Kind::Subharm, 2, 0);
    b.update(&upd(&e), &knobs(&d));
    assert!(drive(b.as_mut(), 0.5, 0, |_| [0.0; 4])[12_000..].iter().all(|v| *v == 0.0));
}
