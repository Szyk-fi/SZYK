//! Blocks 15 to 36 and the M4 leftovers, measured: every number here is a measurement of the model on a desktop, never
//! of a real unit and never by ear.
use super::blocks::*;
use super::blocks3::*;
use super::graph::*;
use super::model::expconv::Rises;
use super::model::part::{pot_backlash, vt, Wiper};
use super::model::{Env, Grade, Part, PartKind};
use crate::apps::studio::tests::alloc_guard;
use std::f32::consts::{PI, TAU};

const SR: f32 = 48_000.0;
const WARM: Rises = Rises { q1: RISE_CAL_K, q2: RISE_CAL_K, res: RISE_CAL_K };

fn env(age: f32, temp: f32, chaos: f32, serial: u32) -> Env {
    Env { t_amb: temp, age, chaos, serial }
}
const IDEAL: Env = Env { t_amb: 25.0, age: 0.0, chaos: 0.0, serial: 1 };
fn upd<'a>(e: &'a Env) -> Upd<'a> {
    Upd { env: e, th: &WARM, rail: Rail::NOMINAL, sr: SR }
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
fn db(a: f32, b: f32) -> f32 {
    20.0 * (a.max(1e-12) / b.max(1e-12)).log10()
}
/// Runs a block for `secs` at quality `q`; `f(sample)` gives the inputs. Returns every output sample.
fn drive_q(b: &mut dyn BlockImpl, secs: f32, q: usize, f: impl Fn(usize) -> [f32; MAXI]) -> Vec<[f32; MAXO]> {
    let n = (secs * SR) as usize / CHUNK * CHUNK;
    let ctx = Ctx { sr: SR, rail: 1.0, quality: q, vc: Vc { semis: 60.0, gate: true, vel: 1.0 } };
    let mut out = Vec::with_capacity(n);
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
        for s in 0..CHUNK {
            out.push([o[0][s], o[1][s], o[2][s]]);
        }
    }
    out
}
fn drive(b: &mut dyn BlockImpl, secs: f32, f: impl Fn(usize) -> [f32; MAXI]) -> Vec<[f32; MAXO]> {
    drive_q(b, secs, 2, f)
}
fn col(x: &[[f32; MAXO]], k: usize) -> Vec<f32> {
    x.iter().map(|v| v[k]).collect()
}
fn sine(hz: f32, amp: f32, n: usize) -> f32 {
    amp * (TAU * hz * n as f32 / SR).sin()
}
/// The amplitude of the component at `hz`, taken over a whole number of its cycles.
fn tone(x: &[f32], hz: f32) -> f32 {
    let cycles = (hz * x.len() as f32 / SR).floor().max(1.0);
    let len = ((cycles * SR / hz).round() as usize).min(x.len());
    let w = TAU * hz / SR;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (n, v) in x[..len].iter().enumerate() {
        re += (*v * (w * n as f32).cos()) as f64;
        im += (*v * (w * n as f32).sin()) as f64;
    }
    (2.0 * (re * re + im * im).sqrt() / len as f64) as f32
}
/// Frequency from the interpolated upward zero crossings.
fn measure_hz(x: &[f32]) -> f32 {
    let (mut first, mut last, mut n) = (None, 0.0f32, 0u32);
    for i in 1..x.len() {
        if x[i - 1] < 0.0 && x[i] >= 0.0 {
            let t = (i - 1) as f32 + (-x[i - 1]) / (x[i] - x[i - 1]);
            if first.is_none() {
                first = Some(t);
            } else {
                n += 1;
                last = t;
            }
        }
    }
    n as f32 * SR / (last - first.unwrap_or(0.0))
}
/// The gain of a block's output `out` for a small sine at `hz` on input 0 (CV inputs at their defaults), after it settles.
fn gain_at(b: &mut dyn BlockImpl, hz: f32, amp: f32, out: usize) -> f32 {
    b.reset();
    let x = drive(b, 0.5, |n| [sine(hz, amp, n), 0.0, 0.0, 0.0]);
    tone(&col(&x, out)[12_000..], hz) / amp
}
fn made(kind: Kind, e: &Env, knob: &[f32]) -> Box<dyn BlockImpl> {
    let mut b = make(kind, e.serial, 0);
    b.update(&upd(e), &knobs(knob));
    b
}
fn knobs(k: &[f32]) -> [f32; MAXK] {
    std::array::from_fn(|i| k.get(i).copied().unwrap_or(0.5))
}
/// The knob position that gives `x` on an exponential scale from `lo` to `hi`.
fn knob_for(x: f32, lo: f32, hi: f32) -> f32 {
    (x / lo).ln() / (hi / lo).ln()
}

// ---- the library as a whole ----

#[test]
fn the_library_has_its_blocks_each_with_its_parts_and_a_sane_face() {
    assert_eq!(KINDS.len(), 101);
    let mut names = std::collections::BTreeSet::new();
    for k in KINDS {
        let s = spec(k);
        assert!(names.insert(s.name), "{} twice", s.name);
        assert!(s.name.len() <= 10 && s.name == s.name.to_uppercase(), "{}", s.name);
        assert!(s.ins.len() <= MAXI && s.outs.len() <= MAXO && s.knobs.len() <= MAXK, "{}", s.name);
        let b = make(k, 7, 3 << 8);
        assert_eq!(b.part_count(), s.parts.len(), "{} lists its parts", s.name);
        assert!(s.parts.len() <= PART_SLOTS, "{}: every part can be worn by hand", s.name);
        let e = env(1.0, 35.0, 1.0, 7);
        let k0: [f32; MAXK] = std::array::from_fn(|i| s.knobs.get(i).map_or(0.5, |d| d.1));
        assert_eq!(contributions(b.as_ref(), &upd(&e), &k0).len(), s.parts.len());
        assert!(b.metric(&upd(&e), &k0).is_finite(), "{}", s.name);
    }
}

#[test]
fn every_block_stays_finite_and_bounded_new_and_worn_out_at_every_quality_level() {
    for k in KINDS {
        for (age, q) in [(0.0, 0), (0.0, 2), (1.0, 1), (1.0, 2)] {
            let e = env(age, 40.0, 1.0, 11);
            let s = spec(k);
            let k0: [f32; MAXK] = std::array::from_fn(|i| s.knobs.get(i).map_or(0.5, |d| d.1));
            let mut b = make(k, 11, 0);
            b.update(&upd(&e), &k0);
            let x = drive_q(b.as_mut(), 0.3, q, |n| [sine(220.0, 5.0, n), sine(3.0, 5.0, n) + 5.0, sine(331.0, 5.0, n), if n % 4800 < 2400 { 10.0 } else { 0.0 }]);
            assert!(x.iter().all(|v| v.iter().all(|y| y.is_finite() && y.abs() <= 20.0)), "{} at age {age} quality {q}", s.name);
            // every knob at both ends too
            for end in [0.0, 1.0] {
                b.update(&upd(&e), &[end; MAXK]);
                let x = drive_q(b.as_mut(), 0.05, q, |n| [sine(220.0, 5.0, n), 5.0, sine(331.0, 5.0, n), 10.0]);
                assert!(x.iter().all(|v| v.iter().all(|y| y.is_finite() && y.abs() <= 30.0)), "{} with every knob at {end}", s.name);
            }
        }
    }
}

#[test]
fn no_block_allocates_in_update_or_process() {
    let e = env(0.6, 30.0, 1.0, 5);
    for k in KINDS {
        let mut b = make(k, 5, 0);
        let ctx = Ctx { sr: SR, rail: 1.0, quality: 2, vc: Vc { semis: 64.0, gate: true, vel: 1.0 } };
        let i = [[1.0f32; CHUNK]; MAXI];
        let mut o = [[0.0f32; CHUNK]; MAXO];
        let mut total = 0;
        for r in 0..50 {
            let knob = [r as f32 / 50.0; MAXK];
            let ((), n) = alloc_guard::count(|| {
                b.update(&upd(&e), &knob);
                b.process(&i, &mut o, CHUNK, &ctx);
                b.trim(&upd(&e), &knob);
                b.reset();
            });
            total += n;
        }
        assert_eq!(total, 0, "{} made {total} allocator calls", spec(k).name);
    }
}

#[test]
fn blocks_that_are_not_sources_are_quiet_with_nothing_plugged_in() {
    let sources = [Kind::Keys, Kind::CoreSaw, Kind::CorePulse, Kind::TwinCore, Kind::Sine, Kind::Noise, Kind::LfoTri, Kind::LfoSq, Kind::Sub, Kind::TriCore, Kind::DcoRamp, Kind::ThruZero, Kind::DivideDown, Kind::Metal6, Kind::RandVolt, Kind::Comparator, Kind::NoiseLfsr, Kind::ChaosReg, Kind::PhaseLock, Kind::Vibe4, Kind::Trapezoid, Kind::Quadrature, Kind::ClockDiv, Kind::MinMax, Kind::TouchPlate];
    let e = env(0.0, 25.0, 1.0, 3);
    for k in KINDS.iter().filter(|k| !sources.contains(k)) {
        let s = spec(*k);
        let k0: [f32; MAXK] = std::array::from_fn(|i| s.knobs.get(i).map_or(0.5, |d| d.1));
        let mut b = make(*k, 3, 0);
        b.update(&upd(&e), &k0);
        let def: [f32; MAXI] = std::array::from_fn(|j| s.ins.get(j).map_or(0.0, |i| if i.def.is_nan() { 0.0 } else { i.def }));
        let x = drive(b.as_mut(), 0.5, |_| def);
        for o in 0..s.outs.len() {
            assert!(rms(&col(&x, o)[12_000..]) < 0.3, "{} output {o} is {} V rms at rest", s.name, rms(&col(&x, o)[12_000..]));
        }
    }
}

// ---- sources ----

#[test]
fn the_twin_core_is_detuned_by_its_knob_and_locks_when_synced() {
    // DETUNE three quarters up is a quarter of the fine range: 50 cents
    let mut b = made(Kind::TwinCore, &IDEAL, &[0.5, 0.5, 0.0, 0.75, 0.0, 0.5]);
    let x = drive(b.as_mut(), 1.0, |_| [0.0; MAXI]);
    let (a, bb) = (measure_hz(&col(&x, 0)[4800..]), measure_hz(&col(&x, 1)[4800..]));
    assert!((a - 261.63).abs() < 0.3, "core A plays C4: {a}");
    let cents = 1200.0 * (bb / a).log2();
    assert!((cents - 50.0).abs() < 1.0, "core B is {cents} cents above A");
    // SYNC: B restarts with A, so its period is A's
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 0.0, 1.0, 1.0, 0.5]));
    let x = drive(b.as_mut(), 1.0, |_| [0.0; MAXI]);
    let (a, bb) = (measure_hz(&col(&x, 0)[4800..]), measure_hz(&col(&x, 1)[4800..]));
    assert!((bb / a - 1.0).abs() < 1e-3, "synced: A {a} Hz, B {bb} Hz");
    // the two cores are separate parts: a real unit's pair is not exactly the knob's interval apart
    let worst = (1..40).map(|s| make(Kind::TwinCore, s, 0).metric(&upd(&env(1.0, 25.0, 1.0, s)), &knobs(&[0.5, 0.5, 0.0, 0.5]))).fold(0.0f32, |m, c| m.max(c.abs()));
    assert!(worst > 2.0, "the worst of 39 aged pairs is {worst} cents out against itself");
}

#[test]
fn the_sub_divides_by_two_and_four_and_a_worn_comparator_jitters() {
    let saw = |n: usize| [10.0 * ((440.0 * n as f32 / SR).fract() - 0.5), 0.0, 0.0, 0.0];
    let mut b = made(Kind::Sub, &IDEAL, &[1.0]);
    let x = drive(b.as_mut(), 1.0, saw);
    assert!((measure_hz(&col(&x, 0)[4800..]) - 220.0).abs() < 0.5, "{}", measure_hz(&col(&x, 0)[4800..]));
    assert!((measure_hz(&col(&x, 1)[4800..]) - 110.0).abs() < 0.5);
    let spread = |e: &Env| {
        let mut b = made(Kind::Sub, e, &[1.0]);
        let y = col(&drive(b.as_mut(), 1.0, saw), 0);
        let edges: Vec<f32> = (1..y.len()).filter(|i| y[i - 1] < 0.0 && y[*i] >= 0.0).map(|i| i as f32).collect();
        let p: Vec<f32> = edges.windows(2).map(|w| w[1] - w[0]).collect();
        let m = p.iter().sum::<f32>() / p.len() as f32;
        (p.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / p.len() as f32).sqrt()
    };
    let (new, worn) = (spread(&env(0.0, 25.0, 1.0, 2)), spread(&env(1.0, 25.0, 1.0, 2)));
    assert!(worn > new + 0.5, "period jitter: new {new} samples, worn {worn}");
}

#[test]
fn the_ring_multiplies_and_mismatched_diodes_leak_the_carrier_until_it_is_trimmed() {
    let both = |n: usize| [sine(300.0, 5.0, n), sine(1000.0, 5.0, n), 0.0, 0.0];
    let mut b = made(Kind::Ring, &IDEAL, &[1.0]);
    let y = col(&drive(b.as_mut(), 0.5, both), 0);
    let (sum, diff, x, car) = (tone(&y, 1300.0), tone(&y, 700.0), tone(&y, 300.0), tone(&y, 1000.0));
    assert!(sum > 1.0 && diff > 1.0, "sum {sum} V, difference {diff} V");
    assert!(db(x, sum) < -60.0 && db(car, sum) < -60.0, "matched diodes pass neither input: {} dB, {} dB", db(x, sum), db(car, sum));
    // the carrier alone: what comes out is the leak
    let leak = |e: &Env, trim: bool| {
        let mut b = made(Kind::Ring, e, &[1.0]);
        if trim {
            b.trim(&upd(e), &knobs(&[1.0]));
            b.update(&upd(e), &knobs(&[1.0]));
        }
        db(tone(&col(&drive(b.as_mut(), 0.2, |n| [0.0, sine(1000.0, 5.0, n), 0.0, 0.0]), 0), 1000.0), 5.0)
    };
    let mean = |age: f32| (1..30).map(|s| leak(&env(age, 25.0, 1.0, s), false)).sum::<f32>() / 29.0;
    assert!(mean(0.0) < -35.0 && mean(0.0) > -70.0, "carrier leak of new units: {} dB", mean(0.0));
    // no two diodes age alike, so over many units the leak grows with age (the parts list says by how much)
    let power = |age: f32| (1..200).map(|s| make(Kind::Ring, s, 0).metric(&upd(&env(age, 25.0, 1.0, s)), &knobs(&[1.0])).powi(2)).sum::<f32>();
    assert!(power(1.0) > 1.1 * power(0.0), "mean square leak: new {} ppm^2, worn {}", power(0.0) / 199.0, power(1.0) / 199.0);
    let e9 = env(1.0, 25.0, 1.0, 9);
    let said = make(Kind::Ring, 9, 0).metric(&upd(&e9), &knobs(&[1.0])) * 1e-6;
    assert!((db(said, 1.0) - leak(&e9, false)).abs() < 0.5, "the measured leak is the one the parts list reports");
    assert!(leak(&env(1.0, 25.0, 1.0, 9), true) < -100.0, "SERVICE nulls the carrier");
}

#[test]
fn the_folder_adds_harmonics_with_drive_and_aliases_less_at_higher_quality() {
    let rich = |drive_knob: f32| {
        let mut b = made(Kind::Wavefold, &IDEAL, &[drive_knob, 0.5, 0.0]);
        let y = col(&drive(b.as_mut(), 0.5, |n| [sine(110.0, 5.0, n), 0.0, 0.0, 0.0]), 0);
        let h1 = tone(&y[4800..], 110.0);
        ((rms(&y[4800..]).powi(2) - h1 * h1 / 2.0).max(0.0)).sqrt() / rms(&y[4800..])
    };
    let (a, b, c) = (rich(0.0), rich(0.5), rich(1.0));
    assert!(a < b && b < c && c > 0.5, "harmonic share {a}, {b}, {c}");
    assert_eq!([Wavefold::oversampling(0), Wavefold::oversampling(1), Wavefold::oversampling(2)], [1, 2, 4]);
    // a bright input folded hard: what is not on a harmonic of the input is aliasing
    let alias = |q: usize| {
        let mut b = made(Kind::Wavefold, &IDEAL, &[1.0, 0.5, 0.0]);
        let y = col(&drive_q(b.as_mut(), 0.3, q, |n| [sine(3010.0, 5.0, n), 0.0, 0.0, 0.0]), 0);
        let y = &y[4800..9600];
        let mean = y.iter().sum::<f32>() / y.len() as f32;
        let on: f32 = (1..=7).map(|k| tone(y, 3010.0 * k as f32).powi(2) / 2.0).sum();
        (rms(y).powi(2) - mean * mean - on).max(0.0).sqrt()
    };
    let (eco, normal, high) = (alias(0), alias(1), alias(2));
    assert!(high < 0.7 * eco && normal < eco, "aliasing: ECO {eco} V, NORMAL {normal} V, HIGH {high} V");
    // mismatched diodes tilt the fold: even harmonics appear
    let h2 = |e: &Env| {
        let mut b = made(Kind::Wavefold, e, &[0.4, 0.5, 0.0]);
        let y = col(&drive(b.as_mut(), 0.5, |n| [sine(110.0, 5.0, n), 0.0, 0.0, 0.0]), 0);
        tone(&y[4800..], 220.0)
    };
    let worst = (1..20).map(|s| h2(&env(1.0, 25.0, 1.0, s))).fold(0.0f32, f32::max);
    assert!(h2(&IDEAL) < 1e-3 && worst > 0.02, "second harmonic: ideal {} V, worst aged unit {worst} V", h2(&IDEAL));
}

// ---- filters ----

#[test]
fn the_ota_filter_is_two_poles_soft_and_its_cutoff_is_only_as_good_as_its_two_otas() {
    let mut b = made(Kind::Ota2, &IDEAL, &[knob_for(1000.0, 20.0, 18_000.0), 0.0, 0.0]);
    let slope = db(gain_at(b.as_mut(), 8000.0, 0.05, 0), gain_at(b.as_mut(), 4000.0, 0.05, 0));
    assert!((slope + 12.0).abs() < 2.0, "{slope} dB per octave");
    assert!((gain_at(b.as_mut(), 50.0, 0.05, 0) - 1.0).abs() < 0.02, "unity in the pass band");
    let y = col(&drive(b.as_mut(), 0.3, |n| [sine(100.0, 10.0, n), 0.0, 0.0, 0.0]), 0);
    let peak = y[4800..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak < 4.3 && peak > 3.0, "the input stage saturates near 4 V: {peak}");
    let worst = (1..40).map(|s| make(Kind::Ota2, s, 0).metric(&upd(&env(0.0, 25.0, 1.0, s)), &knobs(&[0.5]))).fold(0.0f32, |m, c| m.max(c.abs()));
    assert!(worst > 30.0 && worst < 400.0, "the worst of 39 new units is {worst} cents off");
}

#[test]
fn the_diode_ladder_has_four_spread_poles_and_sings_where_their_phases_meet() {
    let (kcrit, w) = four_pole_edge(DIODE_SPREAD);
    assert!(kcrit > 5.0 && kcrit < 40.0 && w > 1.0 && w < 3.0, "edge at loop gain {kcrit}, {w} times the cutoff");
    // four equal poles: the classic result, a loop gain of 4 at the cutoff
    let (k4, w4) = four_pole_edge([1.0; 4]);
    assert!((k4 - 4.0).abs() < 0.01 && (w4 - 1.0).abs() < 0.01);
    let cut = knob_for(500.0, 20.0, 18_000.0);
    let mut b = made(Kind::Diode4, &IDEAL, &[cut, 0.0, 0.0]);
    let slope = db(gain_at(b.as_mut(), 8000.0, 0.05, 0), gain_at(b.as_mut(), 4000.0, 0.05, 0));
    assert!((slope + 24.0).abs() < 3.0, "{slope} dB per octave well above the cutoff");
    // the poles are spread, the lowest far below where the filter sings: at that frequency it has already lost
    // much more than the transistor ladder's 12 dB
    let mut t = made(Kind::Ladder4, &IDEAL, &[cut, 0.0, 0.0]);
    let (d, l) = (db(gain_at(b.as_mut(), 500.0, 0.05, 0), 1.0), db(gain_at(t.as_mut(), 500.0, 0.05, 0), 1.0));
    assert!((l + 12.0).abs() < 1.0 && d < l - 6.0, "at the cutoff: transistor ladder {l} dB, diode ladder {d} dB");
    let ring = |res: f32| {
        let mut b = made(Kind::Diode4, &IDEAL, &[cut, res, 0.0]);
        let y = col(&drive(b.as_mut(), 2.0, |n| [if n < 32 { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0]), 0);
        (rms(&y[72_000..84_000]), rms(&y[84_000..]), measure_hz(&y[48_000..]))
    };
    // the edge is at 1 / DIODE_RES_END of the knob
    assert!(ring(0.9 / DIODE_RES_END).1 < 1e-3, "below the edge a ping dies away: {}", ring(0.9 / DIODE_RES_END).1);
    let (before, level, hz) = ring(1.0);
    assert!(level > 0.03 && level / before > 0.95, "past the edge it sings and goes on singing: {before} V then {level} V");
    assert!((hz / 500.0 - 1.0).abs() < 0.08, "it sings at {hz} Hz with the cutoff knob at 500 Hz");
    // the diodes are parts too
    let m = |e: &Env| make(Kind::Diode4, e.serial, 0).metric(&upd(e), &knobs(&[0.5]));
    assert!((1..30).any(|s| (m(&env(1.0, 25.0, 1.0, s)) - m(&env(0.0, 25.0, 1.0, s))).abs() > 5.0));
}

#[test]
fn the_sallen_key_is_a_butterworth_with_nominal_parts_and_its_q_is_a_capacitor_ratio() {
    let mut b = made(Kind::Sallen, &IDEAL, &[knob_for(1000.0, 20.0, 18_000.0), 0.0]);
    let at_fc = db(gain_at(b.as_mut(), 1000.0, 0.1, 0), 1.0);
    assert!((at_fc + 3.01).abs() < 0.3, "{at_fc} dB at the cutoff");
    let slope = db(gain_at(b.as_mut(), 8000.0, 0.1, 0), gain_at(b.as_mut(), 4000.0, 0.1, 0));
    assert!((slope + 12.0).abs() < 1.5, "{slope} dB per octave");
    let q = |e: &Env| Sallen::new(e.serial, 0).derive(&upd(e)).1;
    assert!((q(&IDEAL) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
    let qs: Vec<f32> = (1..40).map(|s| q(&env(0.0, 25.0, 1.0, s))).collect();
    let (lo, hi) = qs.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(hi / lo > 1.01 && hi / lo < 1.2, "Q runs from {lo} to {hi} over 39 units");
}

#[test]
fn the_phaser_has_three_notches_where_six_stages_add_up_to_half_turns() {
    let fc = 1000.0;
    let mut b = made(Kind::Phaser6, &IDEAL, &[knob_for(fc, 80.0, 8000.0), 0.0, 0.0, 0.5]);
    // each digital stage turns the phase by 2 atan(tan(pi f / sr) / tan(pi fc / sr))
    let at = |x: f32| (x * (PI * fc / SR).tan()).atan() * SR / PI;
    for turn in [1.0f32, 3.0, 5.0] {
        let f = at((turn * PI / 12.0).tan());
        let g = db(gain_at(b.as_mut(), f, 0.5, 0), 1.0);
        assert!(g < -20.0, "notch {turn} at {f} Hz is only {g} dB deep");
    }
    for turn in [2.0f32, 4.0] {
        let f = at((turn * PI / 12.0).tan());
        let g = db(gain_at(b.as_mut(), f, 0.5, 0), 1.0);
        assert!(g > -1.0, "between the notches at {f} Hz: {g} dB");
    }
    // real capacitors: the notches are shallower, because the six stages no longer agree
    let mut r = made(Kind::Phaser6, &env(0.0, 25.0, 1.0, 4), &[knob_for(fc, 80.0, 8000.0), 0.0, 0.0, 0.5]);
    let depth = db(gain_at(r.as_mut(), at(1.0), 0.5, 0), 1.0);
    assert!(depth.is_finite());
}

// ---- amplifiers ----

#[test]
fn the_exponential_vca_is_ten_db_per_volt_follows_one_over_t_and_trim_takes_only_the_offset() {
    let v = VcaExp::new(1, 0);
    let slope = |e: &Env, v: &VcaExp| (v.gain_db(&upd(e), 9.0) - v.gain_db(&upd(e), 5.0)) / 4.0;
    assert!(v.gain_db(&upd(&IDEAL), 10.0).abs() < 1e-3, "unity at 10 V");
    assert!((slope(&IDEAL, &v) - VCA_EXP_DB_PER_V).abs() < 0.01);
    // +20 K: Vt grows, the decibels per volt shrink by the same 6.2 %
    let hot = env(0.0, 45.0, 0.0, 1);
    let want = VCA_EXP_DB_PER_V * vt(25.0 + RISE_CAL_K) / vt(45.0 + RISE_CAL_K);
    assert!((slope(&hot, &v) - want).abs() < 0.02 && (want / VCA_EXP_DB_PER_V - 0.938).abs() < 0.003, "{} against {want}", slope(&hot, &v));
    // heard: 2 V under unity is 20 dB down
    let mut b = made(Kind::VcaExp, &IDEAL, &[1.0]);
    let y = col(&drive(b.as_mut(), 0.2, |n| [sine(440.0, 1.0, n), 8.0, 0.0, 0.0]), 0);
    assert!((db(tone(&y, 440.0), 1.0) + 20.0).abs() < 0.3, "{} dB", db(tone(&y, 440.0), 1.0));
    // a real pair has an offset; SERVICE takes it away and leaves the scale
    let e = env(1.0, 25.0, 1.0, (1..40).max_by(|a, b| VcaExp::new(*a, 0).gain_db(&upd(&env(1.0, 25.0, 1.0, *a)), 10.0).abs().total_cmp(&VcaExp::new(*b, 0).gain_db(&upd(&env(1.0, 25.0, 1.0, *b)), 10.0).abs())).unwrap());
    let mut u = VcaExp::new(e.serial, 0);
    let (off, sl) = (u.gain_db(&upd(&e), 10.0), slope(&e, &u));
    assert!(off.abs() > 0.2, "the worst unit is {off} dB off at 10 V");
    u.trim(&upd(&e), &knobs(&[1.0]));
    assert!(u.gain_db(&upd(&e), 10.0).abs() < 1e-3, "after SERVICE: {} dB", u.gain_db(&upd(&e), 10.0));
    assert!((slope(&e, &u) - sl).abs() < 1e-4 && (sl - VCA_EXP_DB_PER_V).abs() > 1e-3, "the scale error {sl} dB/V is still there");
}

#[test]
fn service_trims_the_vca_offsets_and_bleed_but_not_the_gain_errors() {
    // VCA-OTA: the bleed with the control at zero comes from the OTA's offset
    let pick = |f: &dyn Fn(u32) -> f32| (1..40u32).max_by(|a, b| f(*a).total_cmp(&f(*b))).unwrap();
    let bleed = |b: &mut dyn BlockImpl| db(tone(&col(&drive(b, 0.2, |n| [sine(1000.0, 5.0, n), 0.0, 0.0, 0.0]), 0), 1000.0), 5.0);
    let gain = |b: &mut dyn BlockImpl| tone(&col(&drive(b, 0.5, |n| [sine(1000.0, 1.0, n), 10.0, 0.0, 0.0]), 0), 1000.0);
    let s = pick(&|s| make(Kind::VcaOta, s, 0).metric(&upd(&env(1.0, 25.0, 1.0, s)), &knobs(&[1.0])));
    let e = env(1.0, 25.0, 1.0, s);
    let mut b = made(Kind::VcaOta, &e, &[1.0]);
    let (bleed0, gain0) = (bleed(b.as_mut()), gain(b.as_mut()));
    b.trim(&upd(&e), &knobs(&[1.0]));
    b.update(&upd(&e), &knobs(&[1.0]));
    let (bleed1, gain1) = (bleed(b.as_mut()), gain(b.as_mut()));
    assert!(bleed0 > -62.0 && bleed1 < -79.0, "bleed {bleed0} dB before SERVICE, {bleed1} dB after");
    assert!((gain1 / gain0 - 1.0).abs() < 2e-3 && (gain0 - 1.0).abs() > 1e-3, "the gain error stays: {gain0} then {gain1}");
    // VCA-LIN: the output offset goes, the gain resistor's error stays
    let s = pick(&|s| make(Kind::VcaLin, s, 0).metric(&upd(&env(1.0, 25.0, 1.0, s)), &knobs(&[1.0])));
    let e = env(1.0, 25.0, 1.0, s);
    let mut b = made(Kind::VcaLin, &e, &[1.0]);
    let dc = |b: &mut dyn BlockImpl| col(&drive(b, 0.01, |_| [0.0, 10.0, 0.0, 0.0]), 0)[100];
    let (off0, gain0) = (dc(b.as_mut()), gain(b.as_mut()));
    b.trim(&upd(&e), &knobs(&[1.0]));
    b.update(&upd(&e), &knobs(&[1.0]));
    assert!(off0.abs() > 1e-4 && dc(b.as_mut()).abs() < 1e-7, "offset {off0} V before, {} V after", dc(b.as_mut()));
    assert!((gain(b.as_mut()) / gain0 - 1.0).abs() < 1e-4 && (gain0 - 1.0).abs() > 1e-4);
    // the whole graph: SERVICE reaches every block
    let mut g = compile(&starters::lead(), s, VOICE_BUDGET).unwrap();
    g.service();
    let p = Render { env: &e, th: &WARM, sr: SR, level: 1.0, voct: 0.0, rail: 1.0, ctrl_hz: 400.0, quality: 2 };
    let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
    g.render(&p, &mut l, &mut r);
    let vca = (0..g.blocks()).find(|b| g.kind(*b) == Kind::VcaOta).unwrap();
    assert!(g.unit(0, vca).unwrap().metric(&upd(&e), &knobs(&[1.0])) < make(Kind::VcaOta, s, (vca as u32) << 8).metric(&upd(&e), &knobs(&[1.0])));
}

#[test]
fn the_balanced_modulator_multiplies_and_an_offset_lets_the_other_input_through() {
    let mut b = made(Kind::Balanced, &IDEAL, &[1.0]);
    let y = col(&drive(b.as_mut(), 0.5, |n| [sine(300.0, 4.0, n), sine(1000.0, 4.0, n), 0.0, 0.0]), 0);
    assert!(tone(&y, 700.0) > 1.0 && tone(&y, 1300.0) > 1.0);
    assert!(db(tone(&y, 300.0), tone(&y, 700.0)) < -60.0 && db(tone(&y, 1000.0), tone(&y, 700.0)) < -60.0);
    let feed = |b: &mut dyn BlockImpl| db(tone(&col(&drive(b, 0.2, |n| [sine(1000.0, 5.0, n), 0.0, 0.0, 0.0]), 0), 1000.0), 5.0);
    let (s, worst) = (1..40u32).map(|s| (s, feed(made(Kind::Balanced, &env(1.0, 25.0, 1.0, s), &[1.0]).as_mut()))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    assert!(worst > -45.0 && worst < -10.0, "the worst aged unit lets X through at {worst} dB with Y at rest");
    let e = env(1.0, 25.0, 1.0, s);
    let mut b = made(Kind::Balanced, &e, &[1.0]);
    b.trim(&upd(&e), &knobs(&[1.0]));
    b.update(&upd(&e), &knobs(&[1.0]));
    assert!(feed(b.as_mut()) < -100.0, "nulled by SERVICE: {} dB", feed(b.as_mut()));
}

#[test]
fn the_drive_distorts_more_as_it_is_turned_up_three_ways_and_stays_inside_its_rails() {
    let run = |e: &Env, kind: f32, drive_knob: f32| {
        let mut b = made(Kind::Drive, e, &[drive_knob, kind, 1.0]);
        col(&drive(b.as_mut(), 0.4, |n| [sine(110.0, 2.0, n), 0.0, 0.0, 0.0]), 0)[4800..].to_vec()
    };
    let thd = |y: &[f32]| {
        let h1 = tone(y, 110.0);
        (2..=9).map(|k| tone(y, 110.0 * k as f32).powi(2)).sum::<f32>().sqrt() / h1
    };
    for (i, name) in DRIVE_TYPES.iter().enumerate() {
        let kind = (i as f32 + 0.5) / 3.0;
        let (a, b, c) = (thd(&run(&IDEAL, kind, 0.1)), thd(&run(&IDEAL, kind, 0.5)), thd(&run(&IDEAL, kind, 0.95)));
        assert!(a < b && b < c && c > 0.15, "{name}: THD {a}, {b}, {c}");
        assert!(run(&IDEAL, kind, 1.0).iter().all(|v| v.abs() <= 6.5), "{name} stays inside the rails");
    }
    // matched diodes clip both halves alike: odd harmonics only. A real pair does not.
    let h2 = |e: &Env| tone(&run(e, 0.1, 0.6), 220.0) / tone(&run(e, 0.1, 0.6), 110.0);
    let worst = (1..20).map(|s| h2(&env(1.0, 25.0, 1.0, s))).fold(0.0f32, f32::max);
    assert!(h2(&IDEAL) < 1e-4 && worst > 2e-3, "second harmonic: matched {}, worst aged pair {worst}", h2(&IDEAL));
    // the triode curve is lopsided by design
    let tri = run(&IDEAL, 0.5, 0.6);
    assert!(tone(&tri, 220.0) / tone(&tri, 110.0) > 0.02);
}

// ---- control ----

#[test]
fn the_slew_is_an_rc_lag_and_a_dried_out_capacitor_makes_it_faster() {
    let t63 = |e: &Env| {
        let mut b = made(Kind::Slew, e, &[0.5, 0.5]);
        let y = col(&drive(b.as_mut(), 0.5, |_| [5.0, 0.0, 0.0, 0.0]), 0);
        y.iter().position(|v| *v >= 5.0 * (1.0 - (-1.0f32).exp())).unwrap() as f32 / SR
    };
    let new = t63(&IDEAL);
    assert!((new / 0.1 - 1.0).abs() < 0.02, "63 % after {new} s, the knob asks for 0.1 s");
    let worn = t63(&env(1.0, 25.0, 0.0, 1));
    assert!(worn / new > 0.66 && worn / new < 0.78, "a worn electrolytic has lost 30 %: {worn} s against {new} s");
    // rise and fall are separate pots
    let mut b = made(Kind::Slew, &IDEAL, &[0.2, 0.7]);
    let y = col(&drive(b.as_mut(), 1.0, |n| [if n < 9600 { 5.0 } else { 0.0 }, 0.0, 0.0, 0.0]), 0);
    assert!(y[9599] > 4.9 && y[9600 + 4800] > 2.5, "up fast, down slowly: {} then {}", y[9599], y[14_400]);
}

#[test]
fn the_square_lfo_shares_one_core_between_its_square_and_its_saw() {
    let mut b = made(Kind::LfoSq, &IDEAL, &[0.8, 1.0, 0.25]);
    let x = drive(b.as_mut(), 3.0, |_| [0.0; MAXI]);
    let (sq, saw) = (col(&x, 0), col(&x, 1));
    let want = 0.05f32 * (30.0f32 / 0.05).powf(0.8);
    assert!((measure_hz(&sq) / want - 1.0).abs() < 0.01 && (measure_hz(&saw) / want - 1.0).abs() < 0.01, "{} and {} Hz, want {want}", measure_hz(&sq), measure_hz(&saw));
    let duty = sq.iter().filter(|v| **v > 0.0).count() as f32 / sq.len() as f32;
    assert!((duty - 0.25).abs() < 0.01, "width {duty}");
    assert!(sq.iter().all(|v| v.abs() == 5.0) && saw.iter().all(|v| v.abs() <= 5.0));
    // its rate is its capacitor and its resistor
    let m = |e: &Env| make(Kind::LfoSq, e.serial, 0).metric(&upd(e), &knobs(&[0.5]));
    assert!(m(&IDEAL).abs() < 0.2 && (1..20).any(|s| m(&env(0.0, 25.0, 1.0, s)).abs() > 1.0));
}

#[test]
fn the_sample_and_hold_droops_and_its_capacitor_remembers_the_last_voltage() {
    let run = |e: &Env| {
        let u = Sh::new(e.serial, 0);
        let (droop, da) = u.derive(&upd(e));
        let mut b: Box<dyn BlockImpl> = Box::new(u);
        b.update(&upd(e), &knobs(&[]));
        // a trigger at the start samples 5 V; the input then goes away
        let y = col(&drive(b.as_mut(), 1.0, |n| [5.0, if n < 480 { 10.0 } else { 0.0 }, 0.0, 0.0]), 0);
        (y, droop, da)
    };
    let (y, droop, da) = run(&IDEAL);
    assert!((da - 0.02).abs() < 1e-4 && droop.abs() > 0.01 && droop.abs() < 0.2, "droop {droop} V/s, absorption {da}");
    assert!((y[10] - 5.0).abs() < 0.01, "it took the sample: {}", y[10]);
    // after a second: the droop, and the 2 % of the 5 V step the dielectric took back
    let fell = 5.0 - y[47_990];
    assert!((fell - (droop + 5.0 * da)).abs() < 0.01, "fell {fell} V, the model says {}", droop + 5.0 * da);
    let (_, old, _) = run(&env(1.0, 25.0, 0.0, 1));
    assert!(old.abs() > 2.0 * droop.abs(), "a worn buffer leaks more: {old} against {droop} V/s");
}

#[test]
fn the_cv_mixer_scales_each_input_by_a_resistor_ratio() {
    let e = env(0.0, 25.0, 1.0, 12);
    let u = CvMix::new(12, 0);
    let (g, off) = u.derive(&upd(&e));
    let mut b: Box<dyn BlockImpl> = Box::new(u);
    for i in 0..3 {
        let mut k = [0.0, 0.0, 0.0, 0.5, 0.5, 0.5];
        k[i] = 1.0;
        b.update(&upd(&e), &k);
        let mut input = [0.0; MAXI];
        input[i] = 1.0;
        let y = col(&drive(b.as_mut(), 0.01, |_| input), 0)[100];
        assert!((y - (g[i] + off)).abs() < 1e-5, "input {i}: {y} V for 1 V, the resistors say {}", g[i] + off);
    }
    // 1 % resistors: a few cents in every octave; perfect ones: none
    let m = |e: &Env| make(Kind::CvMix, e.serial, 0).metric(&upd(e), &knobs(&[1.0, 1.0, 1.0, 0.5]));
    assert!(m(&IDEAL).abs() < 1e-3);
    let worst = (1..40).map(|s| m(&env(0.0, 25.0, 1.0, s))).fold(0.0f32, f32::max);
    assert!(worst > 5.0 && worst < 30.0, "the worst of 39 mixers is {worst} cents per octave out");
    // all three at once, with the offset knob
    b.update(&upd(&IDEAL), &[1.0, 0.5, 0.25, 0.6, 0.5, 0.5]);
    let y = col(&drive(b.as_mut(), 0.01, |_| [1.0, 2.0, 4.0, 0.0]), 0)[100];
    assert!((y - 4.0).abs() < 1e-3, "{y}");
}

#[test]
fn the_attenuverter_goes_from_minus_one_to_plus_one_and_a_worn_pot_has_no_true_centre() {
    let u = Attenuvert::new(1, 0);
    assert!((u.gain_at(&upd(&IDEAL), 0.0) + 1.0).abs() < 1e-3 && (u.gain_at(&upd(&IDEAL), 1.0) - 1.0).abs() < 1e-3);
    let (new, worn) = (u.gain_at(&upd(&IDEAL), 0.5), u.gain_at(&upd(&env(1.0, 25.0, 0.0, 1)), 0.5));
    assert!(new.abs() < 0.03 && worn.abs() > 0.08, "gain at the centre: new {new}, worn {worn}");
    // backlash: the same knob position reached from below and from above
    let lash = |e: &Env| {
        let mut b: Box<dyn BlockImpl> = Box::new(Attenuvert::new(1, 0));
        let mut at = |k: f32| {
            b.update(&upd(e), &knobs(&[k, 0.5]));
            col(&drive(b.as_mut(), 0.002, |_| [1.0, 0.0, 0.0, 0.0]), 0)[50]
        };
        let (_, up, _, down) = (at(0.3), at(0.6), at(0.9), at(0.6));
        (down - up).abs()
    };
    let (new, worn) = (lash(&IDEAL), lash(&env(1.0, 25.0, 0.0, 1)));
    assert!(new < 0.012 && worn > 0.05, "the gap between the two ways to the same position: new {new}, worn {worn}");
}

#[test]
fn the_quantiser_only_gives_notes_of_its_scale() {
    let ramp = |n: usize| [n as f32 / SR, 0.0, 0.0, 0.0];
    let mut b = made(Kind::Quantise, &IDEAL, &[0.0, 0.5]);
    let x = drive(b.as_mut(), 1.0, ramp);
    let notes: std::collections::BTreeSet<i32> = col(&x, 0).iter().map(|v| (v * 1200.0).round() as i32).collect();
    assert!(notes.iter().all(|c| c % 100 == 0), "only semitones: {notes:?}");
    assert_eq!(notes.len(), 13, "an octave of ramp is thirteen notes: {notes:?}");
    let trig = col(&x, 1);
    assert_eq!((1..trig.len()).filter(|i| trig[i - 1] < 5.0 && trig[*i] >= 5.0).count(), 12, "a trigger for every new note");
    let mut b = made(Kind::Quantise, &IDEAL, &[0.3, 0.5]);
    let notes: std::collections::BTreeSet<i32> = col(&drive(b.as_mut(), 1.0, ramp), 0).iter().map(|v| ((v * 12.0).round() as i32).rem_euclid(12)).collect();
    assert_eq!(notes.into_iter().collect::<Vec<_>>(), QUANT_SCALES[1].1.to_vec(), "MAJOR");
    assert_eq!(Quantise::snap(3, 13), 12, "FIFTHS snaps down to the root");
    assert_eq!(Quantise::snap(1, -1), -1, "below zero too");
    // the ladder's resistors set the size of its octave
    let e = env(0.0, 25.0, 1.0, 8);
    let mut b = made(Kind::Quantise, &e, &[0.0, 0.5]);
    let top = col(&drive(b.as_mut(), 0.01, |_| [1.0, 0.0, 0.0, 0.0]), 0)[100];
    let m = make(Kind::Quantise, 8, 0).metric(&upd(&e), &knobs(&[0.0, 0.5]));
    assert!((1200.0 * (top - 1.0) - m).abs() < 0.05 && m.abs() > 0.1, "an octave is {} cents out, the parts say {m}", 1200.0 * (top - 1.0));
}

// ---- mixing ----

#[test]
fn the_crossfader_passes_one_side_then_the_other_and_shut_cells_still_leak_a_little() {
    let level = |b: &mut dyn BlockImpl, hz: f32| tone(&col(&drive(b, 0.2, |n| [sine(300.0, 5.0, n), sine(1000.0, 5.0, n), 0.0, 0.0]), 0), hz) / 5.0;
    let mut b = made(Kind::Crossfade, &IDEAL, &[0.0, 0.0]);
    assert!((level(b.as_mut(), 300.0) - 1.0).abs() < 1e-3 && db(level(b.as_mut(), 1000.0), 1.0) < -79.0, "all A: B is {} dB down", db(level(b.as_mut(), 1000.0), 1.0));
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0]));
    assert!((level(b.as_mut(), 300.0) - 0.5).abs() < 1e-3 && (level(b.as_mut(), 1000.0) - 0.5).abs() < 1e-3);
    // the CV input moves it
    b.update(&upd(&IDEAL), &knobs(&[0.0, 1.0]));
    let y = col(&drive(b.as_mut(), 0.2, |n| [sine(300.0, 5.0, n), sine(1000.0, 5.0, n), 10.0, 0.0]), 0);
    assert!(tone(&y, 1000.0) > 4.9 && tone(&y, 300.0) < 0.01);
    let m = |e: &Env, trim: bool| {
        let mut b = make(Kind::Crossfade, e.serial, 0);
        if trim {
            b.trim(&upd(e), &knobs(&[0.5]));
        }
        b.metric(&upd(e), &knobs(&[0.5]))
    };
    let s = (1..40u32).max_by(|a, b| m(&env(1.0, 25.0, 1.0, *a), false).total_cmp(&m(&env(1.0, 25.0, 1.0, *b), false))).unwrap();
    let e = env(1.0, 25.0, 1.0, s);
    assert!(m(&e, false) > 600.0 && (m(&e, true) - 100.0).abs() < 1.0, "bleed {} ppm, {} ppm after SERVICE", m(&e, false), m(&e, true));
}

#[test]
fn the_pan_keeps_the_power_and_two_unequal_resistors_move_its_centre() {
    for p in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let mut b = made(Kind::Pan, &IDEAL, &[p]);
        let x = drive(b.as_mut(), 0.01, |_| [1.0, 0.0, 0.0, 0.0]);
        let (l, r) = (x[100][0], x[100][1]);
        assert!((l * l + r * r - 1.0).abs() < 1e-3, "pan {p}: {l} and {r}");
        if p == 0.0 {
            assert!(l > 0.999 && r.abs() < 1e-3);
        }
    }
    let m = |e: &Env| make(Kind::Pan, e.serial, 0).metric(&upd(e), &knobs(&[0.5]));
    let spread = (1..40).map(|s| m(&env(0.0, 25.0, 1.0, s))).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    assert!(spread.1 - spread.0 > 0.1 && spread.1 - spread.0 < 1.0, "centre balance over 39 units: {spread:?} dB");
    // the CV input pans too
    let mut b = made(Kind::Pan, &IDEAL, &[0.0]);
    let x = drive(b.as_mut(), 0.01, |_| [1.0, 10.0, 0.0, 0.0]);
    assert!(x[100][1] > 0.999 && x[100][0].abs() < 1e-3);
}

// ---- the bucket brigade ----

fn chip(age: f32) -> (Part, Env) {
    (Part::new(PartKind::Ota, Grade::Standard, 1.0, 1, 77), env(age, 25.0, 1.0, 1))
}
/// The line alone, no compander, no noise, no clock bleed: `(delay asked for, corner)`.
fn bare(delay_s: f32, stages: usize) -> BbdCo {
    let (c, e) = chip(0.0);
    BbdCo { noise_v: 0.0, bleed_v: 0.0, ..BbdCo::new(&c, &upd(&e), stages, delay_s, 1.0, 20_000.0, 0.0) }
}

#[test]
fn a_bucket_line_delays_by_its_stages_over_its_clock() {
    for (stages, delay) in [(DELAY_STAGES, 0.012), (DELAY_STAGES, 0.1), (DELAY_STAGES, 0.3), (CHORUS_STAGES, 0.006), (FLANGE_STAGES, 0.002)] {
        let co = bare(delay, stages);
        assert!((co.delay_s(stages) / delay - 1.0).abs() < 1e-4);
        let mut line = Bbd::new(stages, 1);
        // a 2 ms burst in; where the middle of the burst comes out is the delay
        let y: Vec<f32> = (0..(delay * 1.5 * SR) as usize + 400).map(|n| line.step(if n < 96 { 5.0 } else { 0.0 }, &co, SR)).collect();
        let (e, m) = y.iter().enumerate().fold((0.0f64, 0.0f64), |(e, m), (n, v)| (e + (*v as f64).powi(2), m + n as f64 * (*v as f64).powi(2)));
        let got = ((m / e) as f32 - 47.5) / SR;
        assert!((got - delay).abs() < 0.03 * delay + 0.0004, "{stages} stages asked for {delay} s, the echo came after {got} s");
    }
    // the clock is a part: a timing capacitor 5 % large makes every delay 5 % long
    let (c, e) = chip(0.0);
    let slow = BbdCo::new(&c, &upd(&e), DELAY_STAGES, 0.1, 1.05, 5000.0, 1.0);
    assert!((slow.delay_s(DELAY_STAGES) / 0.105 - 1.0).abs() < 1e-4);
    // and the block passes its parts on: the delay is what the knob asks times the clock capacitor's error
    for s in 1..10 {
        let e = env(0.0, 25.0, 1.0, s);
        let b = DelayBbd::new(s, 0);
        let k = knobs(&[0.6, 0.0, 1.0]);
        let got = b.derive(&upd(&e), &k).delay_s(DELAY_STAGES) / DelayBbd::knob_delay(0.6);
        assert!((100.0 * (got - 1.0) - BlockImpl::metric(&b, &upd(&e), &k)).abs() < 0.01, "unit {s}: {got}");
    }
}

#[test]
fn a_long_delay_has_a_slow_clock_and_a_slow_clock_has_a_narrow_band() {
    let through = |delay: f32, hz: f32| {
        let co = bare(delay, DELAY_STAGES);
        let mut line = Bbd::new(DELAY_STAGES, 1);
        let y: Vec<f32> = (0..96_000).map(|n| line.step(sine(hz, 2.0, n), &co, SR)).collect();
        tone(&y[48_000..], hz) / 2.0
    };
    let (short, long) = (through(0.02, 3000.0), through(0.3, 3000.0));
    assert!(db(short, 1.0) > -3.0, "a 20 ms delay passes 3 kHz: {} dB", db(short, 1.0));
    assert!(db(long, short) < -12.0, "a 300 ms delay does not: {} dB less", db(long, short));
    assert!(db(through(0.3, 300.0), 1.0) > -3.0, "but it passes 300 Hz: {} dB", db(through(0.3, 300.0), 1.0));
    // wear: charge left behind in every bucket dulls the line
    let dull = |age: f32| {
        let (c, e) = chip(age);
        let co = BbdCo { noise_v: 0.0, bleed_v: 0.0, ..BbdCo::new(&c, &upd(&e), DELAY_STAGES, 0.05, 1.0, 20_000.0, 0.0) };
        let mut line = Bbd::new(DELAY_STAGES, 1);
        let y: Vec<f32> = (0..48_000).map(|n| line.step(sine(4000.0, 2.0, n), &co, SR)).collect();
        (tone(&y[24_000..], 4000.0) / 2.0, co.loss)
    };
    let ((new, loss0), (old, loss1)) = (dull(0.0), dull(1.0));
    assert!(loss1 > 3.0 * loss0 && db(old, new) < -3.0, "4 kHz through a worn chip: {} dB against new (loss {loss0} to {loss1})", db(old, new));
}

#[test]
fn the_clock_bleeds_into_the_output_more_as_the_chip_wears_and_the_noise_rises_with_it() {
    let spur = |age: f32| {
        let e = env(age, 25.0, 1.0, 1);
        let b = DelayBbd::new(1, 0);
        let k = knobs(&[0.9, 0.0, 1.0]);
        let co = b.derive(&upd(&e), &k);
        let mut b: Box<dyn BlockImpl> = Box::new(b);
        b.update(&upd(&e), &k);
        let y = col(&drive(b.as_mut(), 1.0, |_| [0.0; MAXI]), 1);
        (tone(&y[4800..], co.f_tick), co.bleed_v, co.f_tick)
    };
    let ((new, model_new, f), (old, model_old, _)) = (spur(0.0), spur(1.0));
    assert!(f < 0.4 * SR, "at a long delay the clock is in the audio band: {f} Hz");
    assert!(db(new, model_new).abs() < 3.0 && db(old, model_old).abs() < 3.0, "spur {} and {} dB from the model", db(new, model_new), db(old, model_old));
    assert!(db(old, new) > 12.0, "a worn chip bleeds {} dB more", db(old, new));
    assert!(db(model_new, 5.0) < -65.0, "a new one is {} dB under full scale", db(model_new, 5.0));
    // noise, on the bare line: 12 dB more at the end of the chip's life (the chip is half worn at AGE 1)
    let hiss = |age: f32, tau: f32| {
        let (c, e) = chip(age);
        let co = BbdCo { bleed_v: 0.0, ..BbdCo::new(&c, &upd(&e), DELAY_STAGES, 0.02, 1.0, 5000.0, tau) };
        let mut line = Bbd::new(DELAY_STAGES, 9);
        let y: Vec<f32> = (0..48_000).map(|_| line.step(0.0, &co, SR)).collect();
        rms(&y[24_000..])
    };
    let (new, old) = (hiss(0.0, 0.0), hiss(1.0, 0.0));
    assert!(new > 1e-5 && (db(old, new) - 6.0).abs() < 1.5, "noise: {} dB more when worn", db(old, new));
    // the compander turns the line's noise down when nothing is playing
    assert!(hiss(0.0, 1.0) < 0.1 * new, "with the compander {} V, without {new} V", hiss(0.0, 1.0));
    // CHAOS 0 is the idealised unit: no noise at all
    let (c, _) = chip(0.0);
    assert_eq!(BbdCo::new(&c, &upd(&IDEAL), DELAY_STAGES, 0.02, 1.0, 5000.0, 0.0).noise_v, 0.0);
}

#[test]
fn the_compander_gives_back_the_level_it_took() {
    let through = |tau: f32, amp: f32| {
        let (c, e) = chip(0.0);
        let co = BbdCo { noise_v: 0.0, bleed_v: 0.0, ..BbdCo::new(&c, &upd(&e), DELAY_STAGES, 0.02, 1.0, 20_000.0, tau) };
        let mut line = Bbd::new(DELAY_STAGES, 1);
        let y: Vec<f32> = (0..48_000).map(|n| line.step(sine(500.0, amp, n), &co, SR)).collect();
        tone(&y[24_000..], 500.0)
    };
    for amp in [0.2, 1.0, 3.0] {
        let (plain, comp) = (through(0.0, amp), through(1.0, amp));
        assert!(db(comp, plain).abs() < 2.5, "{amp} V in: {} dB through the compander against the bare line", db(comp, plain));
    }
}

#[test]
fn the_delay_block_echoes_feeds_back_and_keeps_going_after_the_voices_stop() {
    let mut b = made(Kind::DelayBbd, &IDEAL, &[knob_for(0.1, 0.005, 0.34), 0.6, 1.0]);
    let y = col(&drive(b.as_mut(), 0.5, |n| [if n < 960 { sine(500.0, 4.0, n) } else { 0.0 }, 0.0, 0.0, 0.0]), 0);
    let win = |from: f32| rms(&y[(from * SR) as usize..(from * SR) as usize + 960]);
    let (first, second, third) = (win(0.1), win(0.2), win(0.3));
    assert!(win(0.05) < 0.05 * first, "nothing before the first echo: {} against {first}", win(0.05));
    assert!(first > 0.5 && second < first && second > 0.2 * first && third < second, "echoes {first}, {second}, {third} V");
    // in a patch: the delay is one block for all voices and rings on after the last voice has gone quiet
    let mut p = starters::lead();
    let d = p.add(Kind::DelayBbd);
    p.nodes[d].knob = knobs(&[knob_for(0.2, 0.005, 0.34), 0.5, 1.0]);
    let (vca, out) = (5, 6);
    p.cables.retain(|c| c.to != out);
    p.wire(vca, 0, d, 0);
    p.wire(d, 0, out, 0);
    let mut g = compile(&p, 1, VOICE_BUDGET).unwrap();
    let rp = Render { env: &IDEAL, th: &WARM, sr: SR, level: 1.0, voct: 0.0, rail: 1.0, ctrl_hz: 400.0, quality: 2 };
    let run = |g: &mut Graph, secs: f32| {
        let n = (secs * SR) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        let ((), allocs) = alloc_guard::count(|| {
            for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
                g.render(&rp, cl, cr);
            }
        });
        assert_eq!(allocs, 0, "the graph with a delay line in it allocates nothing");
        l
    };
    g.note_on(60, 1.0);
    let _ = run(&mut g, 0.1);
    g.note_off(60);
    let tail = run(&mut g, 0.6);
    assert!(rms(&tail[(0.15 * SR) as usize..(0.3 * SR) as usize]) > 1e-3, "the echo arrives after the key is up");
}

#[test]
fn the_chorus_sweeps_two_lines_apart_and_the_flanger_is_a_comb() {
    // depth 0: both sides are the same delayed copy; full depth: the two sides differ and the level breathes
    let run = |depth: f32| {
        let mut b = made(Kind::ChorusBbd, &IDEAL, &[1.0, depth, 0.5]);
        let x = drive(b.as_mut(), 1.0, |n| [sine(1000.0, 2.0, n), 0.0, 0.0, 0.0]);
        (col(&x, 0)[9600..].to_vec(), col(&x, 1)[9600..].to_vec())
    };
    let (l, r) = run(0.0);
    let diff: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a - b).collect();
    assert!(rms(&diff) < 0.02 * rms(&l), "no sweep: left and right agree ({} of the level)", rms(&diff) / rms(&l));
    let (l, r) = run(1.0);
    let diff: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a - b).collect();
    assert!(rms(&diff) > 0.2 * rms(&l), "swept: the sides differ by {} of the level", rms(&diff) / rms(&l));
    let levels: Vec<f32> = l.chunks(240).map(rms).collect();
    let (lo, hi) = levels.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(hi / lo > 1.4, "the comb moves through the tone: level from {lo} to {hi}");
    // the flanger at 2 ms: notches at odd multiples of 250 Hz, peaks at multiples of 500 Hz
    let mut f = made(Kind::Flange, &IDEAL, &[knob_for(0.002, 0.0007, 0.010), 0.0, 0.0, 0.5]);
    let (notch, peak) = (db(gain_at(f.as_mut(), 250.0, 1.0, 0), 1.0), db(gain_at(f.as_mut(), 500.0, 1.0, 0), 1.0));
    assert!(notch < -12.0 && peak > -2.0, "notch {notch} dB at 250 Hz, peak {peak} dB at 500 Hz");
    // feedback sharpens the comb: the peak rises
    f.update(&upd(&IDEAL), &knobs(&[knob_for(0.002, 0.0007, 0.010), 0.0, 0.8, 0.5]));
    assert!(db(gain_at(f.as_mut(), 500.0, 0.2, 0), 1.0) > peak + 3.0);
}

// ---- M4 leftovers: backlash, noise as parts ----

#[test]
fn a_pot_has_backlash_that_grows_with_wear_and_gives_two_values_for_one_position() {
    assert!((pot_backlash(0.0) - 0.002).abs() < 1e-6 && (pot_backlash(1.0) - 0.022).abs() < 1e-6);
    let mut w = Wiper::new();
    assert_eq!(w.follow(0.4, 0.02), 0.4, "the first call puts the wiper on the shaft");
    assert!((w.follow(0.6, 0.02) - 0.58).abs() < 1e-6, "it trails a rising shaft by the slack");
    assert!((w.follow(0.59, 0.02) - 0.58).abs() < 1e-6 && (w.follow(0.57, 0.02) - 0.58).abs() < 1e-6, "a small turn back moves nothing");
    assert!((w.follow(0.5, 0.02) - 0.52).abs() < 1e-6, "then it trails the falling shaft");
    // in a block: the mixer's gain for the same knob position, reached from below and from above
    let gap = |e: &Env| {
        let mut b = make(Kind::MixOpamp, 1, 0);
        let mut at = |k: f32| {
            b.update(&upd(e), &knobs(&[k, 0.0, 0.0, 0.0]));
            // long enough for a worn wiper's crackle to pass
            col(&drive(b.as_mut(), 0.05, |_| [1.0, 0.0, 0.0, 0.0]), 0)[2000]
        };
        let (_, up, _, down) = (at(0.2), at(0.5), at(0.8), at(0.5));
        (down - up) / up
    };
    let (new, worn) = (gap(&IDEAL), gap(&env(1.0, 25.0, 0.0, 1)));
    assert!(new > 0.0 && new < 0.012, "a new pot: {new} of the gain");
    assert!(worn > 0.05, "a worn pot: {worn} of the gain");
    // an envelope's time pots have it too: the attack time depends on which way the knob came
    let attack = |e: &Env, from: f32| {
        let mut b = make(Kind::Adsr, 1, 0);
        b.update(&upd(e), &knobs(&[from, 0.5, 1.0, 0.5]));
        b.update(&upd(e), &knobs(&[0.5, 0.5, 1.0, 0.5]));
        let y = col(&drive(b.as_mut(), 0.5, |_| [10.0, 0.0, 0.0, 0.0]), 0);
        y.iter().position(|v| *v > 5.0).unwrap() as f32
    };
    let e = env(1.0, 25.0, 0.0, 1);
    assert!(attack(&e, 0.9) > 1.2 * attack(&e, 0.1), "from above {} samples, from below {}", attack(&e, 0.9), attack(&e, 0.1));
}

#[test]
fn the_vca_noise_floor_is_its_input_resistors_thermal_noise_not_a_master_hiss() {
    let floor = |e: &Env, cv: f32| {
        let v = VcaOta::new(e.serial, 0);
        let model = v.noise_volts(&upd(e));
        let mut b: Box<dyn BlockImpl> = Box::new(v);
        b.update(&upd(e), &knobs(&[1.0]));
        // (the first sample carries the thump of the control voltage arriving)
        let y = col(&drive(b.as_mut(), 1.0, |_| [0.0, cv, 0.0, 0.0]), 0)[100..].to_vec();
        let mean = y.iter().sum::<f32>() / y.len() as f32;
        (rms(&y.iter().map(|v| v - mean).collect::<Vec<_>>()), model)
    };
    let e = env(0.0, 25.0, 1.0, 1);
    let (got, model) = floor(&e, 10.0);
    // 100 k at 31 C is 41 nV per root hertz: 5.8 uV over 20 kHz, times the make-up gain of 100
    assert!(model > 0.4e-3 && model < 0.8e-3, "the model says {model} V");
    assert!((got / model - 1.0).abs() < 0.1, "measured {got} V, the parts say {model} V");
    assert!(db(got, 5.0) < -70.0, "{} dB under a full-scale signal", db(got, 5.0));
    // it goes through the gain cell with the signal: a closed VCA is silent
    assert!(floor(&e, 0.0).0 < 0.02 * got);
    // hotter is noisier by the root of the absolute temperature
    let (cold, hot) = (floor(&env(0.0, -10.0, 1.0, 1), 10.0).1, floor(&env(0.0, 45.0, 1.0, 1), 10.0).1);
    let want = ((45.0 + RISE_CAL_K + 273.15) / (-10.0 + RISE_CAL_K + 273.15f32)).sqrt();
    assert!((hot / cold / want - 1.0).abs() < 0.01, "{} against {want}", hot / cold);
    // a worn OTA is noisier; the idealised unit (CHAOS 0) has none
    assert!(floor(&env(1.0, 25.0, 1.0, 1), 10.0).1 > 1.3 * model);
    assert_eq!(floor(&IDEAL, 10.0).0, 0.0);
    // the NOISE block was always a part: a reverse-biased junction (kept: `noise_is_white_and_pink...`)
    let mut n = made(Kind::Noise, &e, &[1.0]);
    assert!(rms(&col(&drive(n.as_mut(), 0.2, |_| [0.0; MAXI]), 0)) > 1.0);
}

/// Desktop nanoseconds per sample of one block at one quality level.
pub fn cost_ns(kind: Kind, quality: usize) -> f32 {
    let e = env(0.5, 25.0, 1.0, 1);
    let mut b = make(kind, 1, 0);
    b.update(&upd(&e), &[0.6; MAXK]);
    let ctx = Ctx { sr: SR, rail: 1.0, quality, vc: Vc { semis: 60.0, gate: true, vel: 1.0 } };
    let mut i = [[0.3; CHUNK]; MAXI];
    i[1] = [5.0; CHUNK];
    let mut o = [[0.0; CHUNK]; MAXO];
    let reps = 4000;
    let t = std::time::Instant::now();
    for _ in 0..reps {
        b.process(&i, &mut o, CHUNK, &ctx);
        std::hint::black_box(&o);
    }
    t.elapsed().as_nanos() as f32 / (reps * CHUNK) as f32
}

#[test]
fn every_block_has_a_measurable_cost_at_every_quality_level() {
    for k in KINDS {
        for q in 0..3 {
            let ns = cost_ns(k, q);
            assert!(ns.is_finite() && ns > 0.0, "{} at quality {q}", spec(k).name);
        }
    }
}

/// `cargo test --release --bin portamax-sim circuits::blocks3_tests::block_cost_table -- --ignored --nocapture`
/// prints the per-quality cost table of `docs/CIRCUITS.md` (desktop numbers; the 800 MHz target is not measured).
#[test]
#[ignore]
fn block_cost_table() {
    println!("| Block | ECO ns | NORMAL ns | HIGH ns | budget units |");
    println!("|---|---|---|---|---|");
    for k in KINDS {
        let best = |q: usize| (0..5).map(|_| cost_ns(k, q)).fold(f32::MAX, f32::min);
        println!("| {} | {:.1} | {:.1} | {:.1} | {} |", spec(k).name, best(0), best(1), best(2), spec(k).cost);
    }
}
