//! Catalogue blocks 23 to 30 (sequencing, logic, random, control), each with its acceptance test from the
//! catalogue. Every number is a measurement of the model on a desktop, never of a real unit and never by ear.
use super::blocks::*;
use super::blocks5_tests::*;
use super::blocks8::*;
use super::model::expconv::Rises;
use super::model::{Env, Wear};

/// A clock of `hz` with a 25 % pulse.
fn clock(n: usize, hz: f32) -> f32 {
    if (n as f32 * hz / SR).fract() < 0.25 {
        10.0
    } else {
        0.0
    }
}
/// The samples at which `x` goes from low to high.
fn edges(x: &[f32]) -> Vec<usize> {
    (1..x.len()).filter(|n| x[*n] > 5.0 && x[n - 1] <= 5.0).collect()
}
fn mean(x: &[f32]) -> f32 {
    x.iter().sum::<f32>() / x.len() as f32
}

// ---- 23 SEQ-8: step voltages repeat within 1 mV from cycle to cycle; with worn pots the spread is several mV ----
#[test]
fn seq_8_repeats_its_steps_to_a_millivolt_until_its_pots_wear() {
    let k = knobs(&[0.1, 0.35, 0.6, 0.9, 0.75, 1.0]);
    let want = Seq8::steps(&k);
    assert!((want[0] + 1.6).abs() < 1e-5 && (want[4] - want[0] - 1.0).abs() < 1e-5, "{want:?}");
    // 20 cycles of eight steps at 16 Hz: the voltage in the middle of every step
    let play = |b: &mut dyn BlockImpl| -> Vec<[f32; 8]> {
        b.reset();
        let cv = drive(b, 10.5, 0, |n| [clock(n + 1, 16.0), 0.0, 0.0, 0.0]);
        (0..20).map(|cyc| std::array::from_fn(|j| cv[(cyc * 8 + j) * 3000 + 1500])).collect()
    };
    let mut b = nominal(Kind::Seq8);
    b.update(&upd(&IDEAL), &k);
    let cycles = play(b.as_mut());
    // the first clock moves it to step 2: a cycle reads steps 2..8, 1
    for j in 0..8 {
        let step = (j + 1) % 8;
        let v: Vec<f32> = cycles.iter().map(|c| c[j]).collect();
        let (lo, hi) = (v.iter().cloned().fold(f32::MAX, f32::min), v.iter().cloned().fold(f32::MIN, f32::max));
        assert!(hi - lo < 0.001, "step {}: {} mV from cycle to cycle", step + 1, 1000.0 * (hi - lo));
        // (a little of the next step's voltage leaks in: 0.2 %)
        assert!((v[0] - want[step]).abs() < 0.012, "step {}: {} V for {}", step + 1, v[0], want[step]);
    }
    // a real new unit: still inside a millivolt
    let fresh = env(0.0, 25.0, 1.0, 6);
    let mut u = make(Kind::Seq8, 6, 0);
    u.update(&upd(&fresh), &k);
    let cycles = play(u.as_mut());
    let spread = |cycles: &[[f32; 8]]| (0..8).map(|j| cycles.iter().map(|c| c[j]).fold(f32::MIN, f32::max) - cycles.iter().map(|c| c[j]).fold(f32::MAX, f32::min)).fold(0.0f32, f32::max);
    assert!(spread(&cycles) < 0.001, "a new unit: {} mV", 1000.0 * spread(&cycles));
    // worn pots: several millivolts (a cent is 0.83 mV)
    let old = env(1.0, 25.0, 1.0, 6);
    u.update(&upd(&old), &k);
    let worn = spread(&play(u.as_mut()));
    assert!(worn > 0.003 && worn < 0.08, "worn pots: {} mV", 1000.0 * worn);
    assert!(u.metric(&upd(&old), &k) > u.metric(&upd(&fresh), &k));
    // GATE follows the clock, STEP1 is high on the first step only, LENGTH shortens the row
    b.update(&upd(&IDEAL), &knobs(&[0.1, 0.35, 0.6, 0.9, 0.75, 3.0 / 7.0]));
    b.reset();
    let [cv, gate, first] = drive_all(b.as_mut(), 2.0, |n| [clock(n + 1, 16.0), 0.0, 0.0, 0.0]);
    assert_eq!(edges(&gate).len(), 32);
    assert_eq!(edges(&first).len(), 8, "four steps: STEP1 every fourth clock");
    assert!((cv[3 * 3000 + 1500] - want[0]).abs() < 0.012 && (cv[1500] - want[1]).abs() < 0.012);
    // DIR runs it backwards, RESET takes it to step 1
    b.update(&upd(&IDEAL), &k);
    b.reset();
    let cv = drive(b.as_mut(), 1.0, 0, |n| [clock(n + 1, 16.0), if n == 40_000 { 10.0 } else { 0.0 }, 10.0, 0.0]);
    assert!((cv[1500] - want[7]).abs() < 0.012 && (cv[4500] - want[6]).abs() < 0.012, "backwards: {} then {}", cv[1500], cv[4500]);
    assert!((cv[40_100] - want[0]).abs() < 0.012, "reset: {}", cv[40_100]);
}

// ---- 24 CLOCK: 120 BPM held within +-0.3 % over 10 K; period jitter under 0.1 % rms; swing from 50 to 75 % ----
#[test]
fn clock_holds_its_tempo_to_a_third_of_a_percent_over_ten_kelvin_jitters_a_little_and_swings() {
    let k120 = Clock::bpm_knob(120.0);
    assert!((Clock::knob_bpm(k120) - 120.0).abs() < 0.01 && (spec(Kind::Clock).knobs[0].1 - k120).abs() < 1e-3);
    let periods = |b: &mut dyn BlockImpl, e: &Env, k: &[f32], out: usize, secs: f32| -> Vec<f32> {
        b.update(&upd(e), &knobs(k));
        b.reset();
        let x = drive(b, secs, out, |_| [0.0, 10.0, 0.0, 0.0]);
        edges(&x).windows(2).map(|w| (w[1] - w[0]) as f32 / SR).collect()
    };
    // a real unit, set up at 25 C, at 20, 25 and 30 C
    let mut b = make(Kind::Clock, 3, 0);
    for temp in [20.0f32, 25.0, 30.0] {
        let e = env(0.0, temp, 1.0, 3);
        let p = periods(b.as_mut(), &e, &[k120, 0.0, 0.5], 0, 60.0);
        let bpm = 60.0 / mean(&p);
        assert!((bpm / 120.0 - 1.0).abs() < 0.003, "{bpm} BPM at {temp} C");
        if temp != 25.0 {
            assert!((bpm - 120.0).abs() > 0.01, "it does drift: {bpm} BPM at {temp} C");
        }
        let jitter = (p.iter().map(|x| (x - mean(&p)).powi(2)).sum::<f32>() / p.len() as f32).sqrt() / mean(&p);
        assert!(jitter < 0.001 && jitter > 0.00005, "period jitter {} % rms at {temp} C", jitter * 100.0);
    }
    // a worn comparator and a sagging supply jitter more
    let old = env(1.0, 25.0, 1.0, 3);
    let unit = Clock::new(3, 0);
    let sag = Upd { env: &old, th: &Rises { q1: RISE_CAL_K, q2: RISE_CAL_K, res: RISE_CAL_K }, rail: Rail { ratio: 0.95 }, sr: SR };
    assert!(unit.derive(&upd(&old)).1 > 3.0 * unit.derive(&upd(&env(0.0, 25.0, 1.0, 3))).1 && unit.derive(&sag).1 > unit.derive(&upd(&old)).1);
    // swing: the first beat's share of each pair
    let mut b = nominal(Kind::Clock);
    for (knob, share) in [(0.0f32, 0.5f32), (0.5, 0.625), (1.0, 0.75)] {
        let p = periods(b.as_mut(), &IDEAL, &[k120, knob, 0.5], 0, 10.0);
        // (the first edge seen is the second beat of the first pair: the first beat starts with the run)
        let got = p[1] / (p[0] + p[1]);
        assert!((got - share).abs() < 0.002 && (p[0] + p[1] - 1.0).abs() < 0.001, "SWING {knob}: {got} of the pair");
    }
    // X2 is twice as fast, /4 a quarter as fast; RATE doubles the tempo per volt; RUN low stops it and the first
    // beat comes with the start
    let count = |b: &mut dyn BlockImpl, out: usize, rate: f32| {
        b.reset();
        edges(&drive(b, 8.01, out, |n| [rate, if n >= 480 { 10.0 } else { 0.0 }, 0.0, 0.0])).len()
    };
    b.update(&upd(&IDEAL), &knobs(&[k120, 0.0, 0.5]));
    assert_eq!((count(b.as_mut(), 0, 0.0), count(b.as_mut(), 1, 0.0), count(b.as_mut(), 2, 0.0), count(b.as_mut(), 0, 1.0)), (16, 32, 4, 32));
    b.reset();
    let x = drive(b.as_mut(), 0.5, 0, |n| [0.0, if n >= 4800 { 10.0 } else { 0.0 }, 0.0, 0.0]);
    assert!(peak(&x[..4800]) == 0.0 && x[4800] == 10.0, "it starts on the beat");
}

// ---- 25 SHIFT REG: stage N is the input N clocks ago within 2 mV at a 10 Hz clock; at a 0.2 Hz clock the droop
// is the set mV/s ----
#[test]
fn shift_reg_passes_a_voltage_down_three_stages_to_two_millivolts_and_droops_as_set() {
    // a new voltage for every clock
    let melody = |step: usize| ((step * 7) % 12) as f32 / 12.0 - 0.4;
    let input = |n: usize, hz: f32| melody((n as f32 * hz / SR) as usize);
    let mut b = nominal(Kind::ShiftReg);
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.0]));
    let outs = drive_all(b.as_mut(), 3.0, |n| [input(n, 10.0), clock(n, 10.0), 0.0, 0.0]);
    for step in 4..28 {
        // just before the next clock
        let at = step * 4800 + 4700;
        for stage in 0..3 {
            let err = outs[stage][at] - melody(step - stage);
            assert!(err.abs() < 0.002, "stage {} at clock {step}: {} mV off", stage + 1, 1000.0 * err);
        }
    }
    // real units too, new
    for serial in [2, 7] {
        let mut u = make(Kind::ShiftReg, serial, 0);
        u.update(&upd(&env(0.0, 25.0, 1.0, serial)), &knobs(&[0.0, 0.0]));
        let outs = drive_all(u.as_mut(), 1.0, |n| [input(n, 10.0), clock(n, 10.0), 0.0, 0.0]);
        let err = outs[2][8 * 4800 + 4700] - melody(6);
        assert!(err.abs() < 0.002 && err != 0.0, "unit {serial}, third stage: {} mV off", 1000.0 * err);
    }
    // DROOP at half: 50 mV/s, read between two clocks 5 s apart
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.5]));
    b.reset();
    let outs = drive_all(b.as_mut(), 12.0, |n| [1.0, clock(n, 0.2), 0.0, 0.0]);
    let slope = (outs[0][6 * 48_000] - outs[0][9 * 48_000]) / 3.0;
    assert!((slope / 0.050 - 1.0).abs() < 0.05, "droop {} mV/s for 50", 1000.0 * slope);
    assert!((1000.0 * slope - b.metric(&upd(&IDEAL), &knobs(&[0.0, 0.5]))).abs() < 2.0);
    // later stages are flatter: each has drooped before it was passed on
    assert!(outs[2][11 * 48_000] < outs[0][11 * 48_000] - 0.3, "{} against {}", outs[2][11 * 48_000], outs[0][11 * 48_000]);
    // a worn buffer droops by itself
    let old = env(1.0, 25.0, 0.0, 1);
    let new = b.metric(&upd(&IDEAL), &knobs(&[0.0, 0.0]));
    b.part_mut(4).wear = Wear::Local(1.0);
    assert!(b.metric(&upd(&old), &knobs(&[0.0, 0.0])) > 3.0 * new && (new - 1.0).abs() < 0.01, "{new} mV/s new");
    // FEEDBACK sends the last stage round again
    let mut b = nominal(Kind::ShiftReg);
    b.update(&upd(&IDEAL), &knobs(&[1.0, 0.0]));
    let outs = drive_all(b.as_mut(), 1.0, |n| [if n < 4800 { 1.0 } else { 0.0 }, clock(n, 10.0), 0.0, 0.0]);
    assert!((outs[0][3 * 4800 + 2400] - 1.0).abs() < 0.01 && outs[0][2 * 4800 + 2400].abs() < 0.01, "the 1 V comes back to the first stage three clocks later");
}

// ---- 26 COMPARATOR: threshold within +-5 mV; with no hysteresis a noisy ramp gives several edges per crossing,
// with 50 mV exactly one ----
#[test]
fn comparator_is_within_five_millivolts_chatters_on_a_noisy_ramp_and_fifty_millivolts_of_hysteresis_cure_it() {
    // a ramp from -1 V to +1 V in 2 s; where the output goes high
    let trip = |b: &mut dyn BlockImpl, thresh: f32| {
        b.reset();
        let x = drive(b, 2.0, 0, |n| [-1.0 + n as f32 / SR, 0.0, 0.0, 0.0]);
        -1.0 + edges(&x)[0] as f32 / SR - thresh
    };
    let mut b = nominal(Kind::Comparator);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0, 0.2]));
    assert!(trip(b.as_mut(), 0.0).abs() < 0.0005);
    b.update(&upd(&IDEAL), &knobs(&[0.53, 0.0, 0.2]));
    assert!(trip(b.as_mut(), 0.3).abs() < 0.0005, "threshold 0.3 V");
    // real units, new and old, cold and warm: inside 5 mV
    let mut worst = 0.0f32;
    for serial in 1..=10 {
        for e in [env(0.0, 25.0, 1.0, serial), env(0.0, -10.0, 1.0, serial), env(0.3, 45.0, 1.0, serial)] {
            let mut u = make(Kind::Comparator, serial, 0);
            u.update(&upd(&e), &knobs(&[0.5, 0.0, 0.2]));
            let off = trip(u.as_mut(), 0.0);
            assert!(off.abs() < 0.005, "unit {serial}: {} mV", off * 1000.0);
            worst = worst.max(off.abs());
        }
    }
    assert!(worst > 0.0005, "and they are not perfect: the worst is {} mV", worst * 1000.0);
    // a slow ramp with 10 mV of noise on it
    let mut seed = 12345u32;
    let noise: Vec<f32> = (0..96_000)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            0.02 * ((seed >> 8) as f32 / 16_777_216.0 - 0.5)
        })
        .collect();
    let crossings = |b: &mut dyn BlockImpl| {
        b.reset();
        edges(&drive(b, 2.0, 0, |n| [-0.2 + 0.2 * n as f32 / SR + noise[n], 0.0, 0.0, 0.0])).len()
    };
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0, 0.2]));
    let chatter = crossings(b.as_mut());
    assert!(chatter > 5, "no hysteresis: {chatter} edges for one crossing");
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.05, 0.2]));
    assert_eq!(crossings(b.as_mut()), 1, "50 mV of hysteresis");
    // NOT is the opposite; WIN is high while A is within the window of B plus the threshold
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0, 0.2]));
    b.reset();
    let [hi, not, win] = drive_all(b.as_mut(), 1.0, |n| [sine(2.0, 5.0, n), 0.0, 0.0, 0.0]);
    assert!(hi.iter().zip(&not).all(|(a, b)| a + b == 10.0));
    let share = win.iter().filter(|v| **v > 5.0).count() as f32 / win.len() as f32;
    assert!((share - 2.0 * (0.2f32).asin() / std::f32::consts::PI).abs() < 0.01, "inside a 1 V window {} of the time", share);
    // audio in: a square of the same pitch, B moves its width
    b.reset();
    let pw = drive(b.as_mut(), 1.0, 0, |n| [sine(220.0, 5.0, n), 2.5, 0.0, 0.0]);
    assert!((measure_hz(&pw[4800..]) - 220.0).abs() < 0.1 && (mean(&pw) / 10.0 - 1.0 / 3.0).abs() < 0.01, "duty {}", mean(&pw) / 10.0);
}

// ---- 27 LOGIC: the truth table is exact for inputs over 3 V and under 1 V; the XOR of 440 and 550 Hz squares has
// its sum and difference lines within 1 dB of the ideal ----
#[test]
fn logic_keeps_its_truth_table_and_its_xor_is_a_ring_modulator_for_squares() {
    let levels = |b: &mut dyn BlockImpl, a: f32, bb: f32| {
        let o = drive_all(b, 0.01, |_| [a, bb, 0.0, 0.0]);
        [o[0][100] > 5.0, o[1][100] > 5.0, o[2][100] > 5.0]
    };
    // every unit, every threshold, on a full and on a sagging supply
    for serial in 1..=8 {
        for thresh in [0.0f32, 0.5, 1.0] {
            for rail in [1.0f32, 0.85] {
                let e = env(1.0, 40.0, 1.0, serial);
                let mut b = make(Kind::Logic, serial, 0);
                b.update(&Upd { env: &e, th: &WARM, rail: Rail { ratio: rail }, sr: SR }, &knobs(&[thresh, 0.0]));
                for (a, la) in [(0.0f32, false), (0.99, false), (3.01, true), (10.0, true)] {
                    for (bb, lb) in [(0.0f32, false), (0.99, false), (3.01, true), (10.0, true)] {
                        assert_eq!(levels(b.as_mut(), a, bb), [la && lb, la || lb, la != lb], "unit {serial}: {a} V and {bb} V");
                    }
                }
            }
        }
    }
    // INVERT: NAND, NOR, XNOR; with nothing in B the third output is NOT A
    let mut b = nominal(Kind::Logic);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 1.0]));
    assert_eq!((levels(b.as_mut(), 10.0, 10.0), levels(b.as_mut(), 0.0, 0.0), levels(b.as_mut(), 10.0, 0.0)), ([false, false, true], [true, true, true], [true, false, false]));
    // a borderline level reads differently on a sagging supply
    let reads = |rail: f32| {
        let mut b = nominal(Kind::Logic);
        b.update(&Upd { env: &IDEAL, th: &WARM, rail: Rail { ratio: rail }, sr: SR }, &knobs(&[0.5, 0.0]));
        levels(b.as_mut(), 1.9, 10.0)[0]
    };
    assert!(!reads(1.0) && reads(0.9), "1.9 V is low on a full supply and high on one 10 % down");
    // XOR at audio rate: two squares in, the lines at 110 Hz and 990 Hz against the product of two ideal squares
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0]));
    let sq = |n: usize, hz: f64| if (n as f64 * hz / SR as f64).fract() < 0.5 { 10.0 } else { 0.0 };
    let x = drive(b.as_mut(), 4.0, 2, |n| [sq(n, 440.0), sq(n, 550.0), 0.0, 0.0]);
    // (the product of two +-1 squares has (4/pi)^2 / 2 at the sum and at the difference of their fundamentals;
    // the gate's output is half of 10 V times that)
    let ideal = 5.0 * (4.0 / std::f32::consts::PI).powi(2) / 2.0;
    for hz in [110.0, 990.0] {
        let got = tone(&x[4800..], hz);
        assert!(db(got, ideal).abs() < 1.0, "{hz} Hz: {} dB from the ideal", db(got, ideal));
    }
    // neither input is left as it went in: nothing at 440 Hz. (There is a line at 550 Hz, and it is the ideal
    // product's own: the fifth harmonic of one square against the third and the fifth of the other.)
    assert!(tone(&x[4800..], 440.0) < 0.01 * ideal, "{} V at 440 Hz", tone(&x[4800..], 440.0));
}

// ---- 28 RAND VOLT: the stepped output's histogram is within 10 % of the target distribution over 10 000 samples;
// CORRELATION full up gives a lag-1 autocorrelation over 0.8 ----
#[test]
fn rand_volt_steps_are_evenly_spread_and_correlation_makes_each_step_remember_the_last() {
    // 10 000 clocks at 1 kHz; one reading per clock
    let steps = |b: &mut dyn BlockImpl| -> Vec<f32> {
        b.reset();
        let x = drive(b, 10.01, 1, |n| [clock(n + 1, 1000.0), 0.0, 0.0, 0.0]);
        (0..10_000).map(|j| x[j * 48 + 24]).collect()
    };
    let mut b = nominal(Kind::RandVolt);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 1.0, 0.0]));
    let v = steps(b.as_mut());
    // the target: even between -5 and +5 V. Ten bins of 1 V, 1000 in each
    let mut bins = [0usize; 10];
    for x in &v {
        assert!(x.abs() <= 5.0, "{x} V");
        bins[((x + 5.0) as usize).min(9)] += 1;
    }
    assert!(bins.iter().all(|c| (*c as f32 / 1000.0 - 1.0).abs() < 0.10), "{bins:?}");
    let lag1 = |v: &[f32]| {
        let m = mean(v);
        v.windows(2).map(|w| (w[0] - m) * (w[1] - m)).sum::<f32>() / v.iter().map(|x| (x - m).powi(2)).sum::<f32>()
    };
    assert!(lag1(&v).abs() < 0.05, "no correlation: {}", lag1(&v));
    b.update(&upd(&IDEAL), &knobs(&[0.5, 1.0, 1.0]));
    let c = lag1(&steps(b.as_mut()));
    assert!(c > 0.8 && c < 0.95, "CORRELATION full up: {c}");
    // SPREAD narrows the range; a tired noise source shrinks it
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.3, 0.0]));
    assert!((peak(&steps(b.as_mut())) / 1.5 - 1.0).abs() < 0.02);
    let old = env(1.0, 25.0, 0.0, 1);
    b.part_mut(0).wear = Wear::Local(1.0);
    b.update(&upd(&old), &knobs(&[0.5, 1.0, 0.0]));
    assert!((peak(&steps(b.as_mut())) / 3.0 - 1.0).abs() < 0.02 && (b.metric(&upd(&old), &knobs(&[])) + 40.0).abs() < 0.1);
    // by itself it steps at RATE, and yields to a clock; FLUX wanders smoothly inside the same range; PULSE is a
    // random gate on about half the steps
    let mut b = nominal(Kind::RandVolt);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 1.0, 0.0]));
    let [flux, step, pulse] = drive_all(b.as_mut(), 60.0, |_| [0.0; 4]);
    let changes = step.windows(2).filter(|w| (w[0] - w[1]).abs() > 0.001).count() as f32 / 60.0;
    assert!((changes / RandVolt::knob_hz(0.5) - 1.0).abs() < 0.03, "{changes} steps a second for {}", RandVolt::knob_hz(0.5));
    let share = edges(&pulse).len() as f32 / (60.0 * RandVolt::knob_hz(0.5));
    assert!((share - 0.5).abs() < 0.1, "PULSE fires on {share} of the steps");
    assert!(rms(&flux) > 1.0 && peak(&flux) <= 10.0 && mean(&flux).abs() < 1.0, "FLUX: {} V rms", rms(&flux));
    let jumps = flux.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(jumps < 0.05, "and it does not jump: {jumps} V a sample at most");
    // the held step droops downward a little
    let unit = RandVolt::new(1, 0);
    assert!(unit.derive(&upd(&env(1.0, 25.0, 1.0, 1))).1 > unit.derive(&upd(&env(0.0, 25.0, 1.0, 1))).1 && unit.derive(&upd(&IDEAL)).1 > 0.0);
}

// ---- 29 ACCENT: three accents 125 ms apart give rising peaks (the second at least 1.15 times, the third at least
// 1.25 times the first); a single accent after 2 s of rest is back at the baseline +-5 % ----
#[test]
fn accent_stacks_when_accents_come_close_together_and_forgets_after_two_seconds() {
    // gates of 60 ms at 0, 125 and 250 ms, then one at 2.25 s; all accented
    let starts = [4800usize, 10_800, 16_800, 16_800 + 96_000];
    let gate = |n: usize| if starts.iter().any(|s| n >= *s && n < s + 2880) { 10.0 } else { 0.0 };
    let peaks = |b: &mut dyn BlockImpl| -> Vec<f32> {
        b.reset();
        let cut = drive(b, 3.0, 0, |n| [gate(n), 10.0, 0.0, 0.0]);
        starts.iter().map(|s| cut[*s..s + 4800].iter().cloned().fold(0.0f32, f32::max)).collect()
    };
    let s = spec(Kind::Accent);
    let k0: [f32; MAXK] = std::array::from_fn(|i| s.knobs.get(i).map_or(0.5, |d| d.1));
    let mut b = nominal(Kind::Accent);
    b.update(&upd(&IDEAL), &k0);
    let p = peaks(b.as_mut());
    assert!(p[1] >= 1.15 * p[0] && p[2] >= 1.25 * p[0] && p[2] > p[1], "peaks {p:?}");
    assert!((p[3] / p[0] - 1.0).abs() < 0.05, "after 2 s of rest: {} against {}", p[3], p[0]);
    assert!(p[0] > 1.0 && p[2] < 10.0, "a sweep of a few volts: {p:?}");
    // every unit stacks; how much is its own capacitor's doing
    let mut third = Vec::new();
    for serial in 1..=10 {
        let e = env(0.0, 25.0, 1.0, serial);
        let mut u = make(Kind::Accent, serial, 0);
        u.update(&upd(&e), &k0);
        let p = peaks(u.as_mut());
        assert!(p[1] >= 1.15 * p[0] && p[2] >= 1.25 * p[0] && (p[3] / p[0] - 1.0).abs() < 0.05, "unit {serial}: {p:?}");
        third.push(p[2] / p[0]);
    }
    let (lo, hi) = (third.iter().cloned().fold(f32::MAX, f32::min), third.iter().cloned().fold(0.0f32, f32::max));
    assert!(hi - lo > 0.05, "the third accent is {lo} to {hi} times the first");
    // a leaky old capacitor forgets sooner: less stacking
    let old = env(1.0, 25.0, 0.0, 1);
    b.part_mut(0).wear = Wear::Local(1.0);
    b.update(&upd(&old), &k0);
    let q = peaks(b.as_mut());
    assert!(q[2] / q[0] < 0.9 * p[2] / p[0], "worn: {} against {}", q[2] / q[0], p[2] / p[0]);
    // an unaccented note has no sweep and is quieter; ENV passes through; RES LINK rounds the sweep off
    let mut b = nominal(Kind::Accent);
    b.update(&upd(&IDEAL), &k0);
    let [cut, vca, _] = drive_all(b.as_mut(), 0.3, |n| [gate(n), 0.0, 1.5, 0.0]);
    assert!(cut.iter().all(|v| *v == 1.5) && vca[6000] == 6.0 && vca[100] == 0.0);
    b.reset();
    let [fast, vca, _] = drive_all(b.as_mut(), 0.3, |n| [gate(n), 10.0, 0.0, 0.0]);
    assert!((vca[6000] - 8.0).abs() < 1e-4, "an accented note is louder: {} V", vca[6000]);
    b.update(&upd(&IDEAL), &[k0[0], k0[1], 1.0, 0.5, 0.5, 0.5]);
    b.reset();
    let slow = drive(b.as_mut(), 0.3, 0, |n| [gate(n), 10.0, 0.0, 0.0]);
    let top = |x: &[f32]| x.iter().position(|v| *v == x.iter().cloned().fold(0.0f32, f32::max)).unwrap();
    assert!(top(&slow) > top(&fast) + 480, "the sweep peaks {} ms later with RES LINK up", (top(&slow) - top(&fast)) as f32 / 48.0);
}

// ---- 30 PROXIMITY: a hand at 5, 15 and 30 cm gives a monotonic voltage that repeats within +-2 % at SMOOTH 50 %;
// the latency from the sensor's value to the voltage is under 15 ms ----
#[test]
fn proximity_turns_two_hand_distances_into_two_voltages_that_repeat_and_follow_within_fifteen_milliseconds() {
    let s = spec(Kind::Proximity);
    let k0: [f32; MAXK] = std::array::from_fn(|i| s.knobs.get(i).map_or(0.5, |d| d.1));
    let at = |cm_a: f32, cm_b: f32| [Proximity::knob_of_cm(cm_a), Proximity::knob_of_cm(cm_b), k0[2], k0[3], k0[4], 0.5];
    // a real unit with its sensor noise: the hand goes to each distance five times
    let e = env(0.2, 25.0, 1.0, 5);
    let mut b = make(Kind::Proximity, 5, 0);
    let mut reads: Vec<Vec<f32>> = vec![Vec::new(); 3];
    for _visit in 0..5 {
        for (j, cm) in [5.0f32, 15.0, 30.0].iter().enumerate() {
            b.update(&upd(&e), &at(*cm, 45.0));
            let x = drive(b.as_mut(), 0.5, 0, |_| [0.0; 4]);
            reads[j].push(mean(&x[12_000..]));
            // inside one visit it holds still to 2 % of full scale too
            assert!(peak(&x[12_000..].iter().map(|v| v - reads[j].last().unwrap()).collect::<Vec<f32>>()) < 0.2, "flutter at {cm} cm");
        }
    }
    let m: Vec<f32> = reads.iter().map(|r| mean(r)).collect();
    assert!(m[0] > m[1] + 1.0 && m[1] > m[2] + 1.0 && m[2] > 0.5, "5 / 15 / 30 cm read {m:?} V");
    for (j, r) in reads.iter().enumerate() {
        let off = r.iter().map(|v| (v - m[j]).abs()).fold(0.0f32, f32::max);
        assert!(off / 10.0 < 0.02, "at {} the readings differ by {} % of full scale", ["5 cm", "15 cm", "30 cm"][j], off * 10.0);
    }
    // the curve: straight with CURVE at zero, ever steeper toward the device with it full up
    let v = |cm: f32, curve: f32| Proximity::volts(Proximity::knob_of_cm(cm), 40.0, curve);
    assert!((v(20.0, 0.0) - 5.0).abs() < 1e-4 && v(40.0, 1.0) == 0.0 && (v(0.0, 1.0) - 10.0).abs() < 1e-4);
    assert!(v(5.0, 1.0) - v(10.0, 1.0) > 3.0 * (v(25.0, 1.0) - v(30.0, 1.0)), "antenna-like");
    for cm in 1..40 {
        assert!(v(cm as f32, 0.7) > v(cm as f32 + 1.0, 0.7), "monotonic at {cm} cm");
    }
    // latency: the hand jumps from 30 cm to 5 cm; half of the way within 15 ms, nine tenths within 30 ms
    let mut b = nominal(Kind::Proximity);
    b.update(&upd(&IDEAL), &at(30.0, 45.0));
    let before = *drive(b.as_mut(), 0.3, 0, |_| [0.0; 4]).last().unwrap();
    b.update(&upd(&IDEAL), &at(5.0, 45.0));
    let x = drive(b.as_mut(), 0.3, 0, |_| [0.0; 4]);
    let after = *x.last().unwrap();
    let reach = |share: f32| x.iter().position(|v| *v >= before + share * (after - before)).unwrap() as f32 / 48.0;
    assert!(reach(0.5) < 15.0 && reach(0.9) < 30.0, "half way after {} ms, nine tenths after {} ms", reach(0.5), reach(0.9));
    // SMOOTH at zero lets the sensor's noise through as flutter; the block says so
    let flutter = |smooth: f32| {
        let mut b = make(Kind::Proximity, 5, 0);
        let mut k = at(15.0, 45.0);
        k[4] = smooth;
        b.update(&upd(&e), &k);
        let x = drive(b.as_mut(), 1.0, 0, |_| [0.0; 4]);
        rms(&x[24_000..].iter().map(|v| v - mean(&x[24_000..])).collect::<Vec<f32>>())
    };
    assert!(flutter(0.0) > 2.0 * flutter(0.5) && flutter(0.5) > 0.0, "{} V at SMOOTH 0, {} V at 50 %", flutter(0.0), flutter(0.5));
    // the zero point wanders with temperature, each antenna its own way; NEAR goes high when a hand is close
    let unit = Proximity::new(5, 0);
    let (cold, hot) = (unit.derive(&upd(&env(0.0, 5.0, 1.0, 5))), unit.derive(&upd(&env(0.0, 45.0, 1.0, 5))));
    assert!((hot[0] - cold[0]).abs() > 0.02 && unit.derive(&upd(&env(0.0, 25.0, 1.0, 5)))[0].abs() < 1e-4, "zero wanders {} of full scale over 40 K", hot[0] - cold[0]);
    let near = |cm: f32| {
        let mut b = nominal(Kind::Proximity);
        b.update(&upd(&IDEAL), &at(45.0, cm));
        *drive(b.as_mut(), 0.3, 2, |_| [0.0; 4]).last().unwrap()
    };
    assert!(near(3.0) == 10.0 && near(20.0) == 0.0);
}

// ---- the five collections that show the catalogue blocks: each plays through the real graph, new and aged ----
#[test]
fn the_catalogue_collections_play_while_a_key_is_held_and_go_quiet_after_it() {
    use super::collections;
    use super::graph::{compile, Render, VOICE_BUDGET};
    assert_eq!(&collections::NAMES[12..17], ["DRUM KIT", "ENSEMBLE", "WEST COAST", "SEQUENCE", "HAND WAVE"]);
    let mut bad: Vec<String> = vec![];
    for c in 12..collections::count() {
        for (age, temp) in [(0.0f32, 25.0f32), (0.74, 25.0), (0.3, 12.0)] {
            let p = collections::build(c);
            let mut g = compile(&p, 3, VOICE_BUDGET).unwrap_or_else(|e| panic!("{}: {e}", collections::NAMES[c]));
            let e = env(age, temp, 1.0, 3);
            let pr = Render { env: &e, th: &WARM, sr: SR, level: 0.7, voct: 0.0, rail: 1.0, ctrl_hz: 400.0, quality: 2 };
            let (mut l, mut r) = (vec![0.0f32; 144_000], vec![0.0f32; 144_000]);
            g.note_on(69, 0.8);
            g.render(&pr, &mut l, &mut r);
            let held = peak(&l).max(peak(&r));
            g.note_off(69);
            g.render(&pr, &mut l, &mut r);
            let tail = peak(&l[139_200..]).max(peak(&r[139_200..]));
            if !(held > 0.12 && held < 0.85) {
                bad.push(format!("{} at age {age}: peak {held}", collections::NAMES[c]));
            }
            if !(tail < 8e-4) {
                bad.push(format!("{} at age {age}: still {tail} three seconds after the key", collections::NAMES[c]));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
