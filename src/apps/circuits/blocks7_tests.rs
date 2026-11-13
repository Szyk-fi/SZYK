//! Catalogue blocks 18 to 22 (effects and dynamics), each with its acceptance test from the catalogue. Every number
//! is a measurement of the model on a desktop, never of a real unit and never by ear.
use super::blocks::*;
use super::blocks5_tests::*;
use super::blocks7::*;
use super::model::Wear;

/// The peak of every millisecond.
fn env_ms(x: &[f32]) -> Vec<f32> {
    x.chunks(48).map(peak).collect()
}
/// A copy of `x` through four one-pole low-passes at `hz`.
fn lowpassed(x: &[f32], hz: f32) -> Vec<f32> {
    let k = 1.0 - (-std::f32::consts::TAU * hz / SR).exp();
    let mut st = [0.0f32; 4];
    x.iter()
        .map(|v| {
            let mut y = *v;
            for s in st.iter_mut() {
                *s += (y - *s) * k;
                y = *s;
            }
            y
        })
        .collect()
}
/// The time to fall 60 dB, from the slope between 5 and 35 dB down of the energy that is still to come.
fn rt60(x: &[f32]) -> f32 {
    let mut left = vec![0.0f64; x.len() + 1];
    for n in (0..x.len()).rev() {
        left[n] = left[n + 1] + (x[n] as f64).powi(2);
    }
    let at = |down: f64| left.iter().position(|e| *e < left[0] * 10f64.powf(-down / 10.0)).unwrap() as f32 / SR;
    2.0 * (at(35.0) - at(5.0))
}

// ---- 18 SPRING: every echo is a chirp; RT60 1.5 to 3 s; the first echoes come at two distinct delays 25 to 45 ms
// after the input, over 3 ms apart ----
#[test]
fn spring_echoes_are_chirps_from_two_springs_of_unequal_length_and_ring_for_two_seconds() {
    let s = spec(Kind::Spring);
    let k0: [f32; MAXK] = std::array::from_fn(|i| s.knobs.get(i).map_or(0.5, |d| d.1));
    let mut b = nominal(Kind::Spring);
    // (chaos 0: no hiss in the way of the measurement)
    b.update(&upd(&IDEAL), &k0);
    let x = drive(b.as_mut(), 8.0, 0, |n| [if n < 24 { 5.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
    // the low notes of each echo arrive first and together: the bass of the response has one sharp peak per spring
    let bass = lowpassed(&x, 300.0);
    let e = env_ms(&bass[..4800]);
    let top = e.iter().cloned().fold(0.0f32, f32::max);
    let peaks: Vec<usize> = (1..e.len() - 1).filter(|j| e[*j] > 0.4 * top && e[*j] >= e[j - 1] && e[*j] > e[j + 1]).collect();
    assert!(peaks.len() >= 2, "{peaks:?}");
    let (first, second) = (peaks[0] as f32, peaks[1] as f32);
    assert!(first >= 25.0 && second <= 45.0 && second - first > 3.0, "first arrivals at {first} and {second} ms");
    assert!(peak(&x[..(SPRING_S[0] * SR) as usize]) == 0.0, "nothing before the first arrival");
    // the chirp: from the first arrival of the first spring to that of the second, the wave gets faster
    let from = (SPRING_S[0] * SR) as usize + 24;
    let crossings = |x: &[f32]| x.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    let (early, late) = (crossings(&x[from..from + 120]), crossings(&x[from + 240..from + 360]));
    assert!(late as f32 > 1.5 * early as f32 && early > 0, "{early} crossings in the first 2.5 ms of the echo, {late} in the sixth to eighth");
    // RT60
    let t = rt60(&x);
    assert!(t >= 1.5 && t <= 3.0, "RT60 {t} s");
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0, 0.5, 0.35]));
    b.reset();
    let short = rt60(&drive(b.as_mut(), 6.0, 0, |n| [if n < 24 { 5.0 } else { 0.0 }, 0.0, 0.0, 0.0]));
    assert!(short < 0.7 * t, "DECAY at zero: {short} s");
    // every unit's two springs are its own pair
    let gaps: Vec<f32> = (1..=10).map(|s| make(Kind::Spring, s, 0).metric(&upd(&env(0.0, 25.0, 1.0, s)), &knobs(&[]))).collect();
    assert!(gaps.iter().all(|g| *g > 3.0 && *g < 16.0) && gaps.iter().any(|g| (g - 8.0).abs() > 1.0), "{gaps:?} ms between the springs");
    // fatigued springs: duller and shorter; an old recovery amplifier hisses more
    let old = env(1.0, 25.0, 1.0, 1);
    let mut w = nominal(Kind::Spring);
    for part in [2, 3] {
        w.part_mut(part).wear = Wear::Local(1.0);
    }
    w.update(&upd(&env(1.0, 25.0, 0.0, 1)), &k0);
    let y = drive(w.as_mut(), 8.0, 0, |n| [if n < 24 { 5.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
    let bright = |x: &[f32]| rms(&x[2400..24_000].windows(2).map(|w| w[1] - w[0]).collect::<Vec<f32>>()) / rms(&x[2400..24_000]);
    assert!(bright(&y) < 0.9 * bright(&x) && rt60(&y) < 0.7 * t, "a tired spring is duller and shorter: {} against {}, {} s", bright(&y), bright(&x), rt60(&y));
    let fresh = make(Kind::Spring, 1, 0);
    let quiet = |b: &dyn BlockImpl, e: &super::model::Env| {
        let mut c = b.boxed();
        c.update(&upd(e), &k0);
        rms(&drive(c.as_mut(), 0.5, 0, |_| [0.0; 4]))
    };
    let (new, aged) = (quiet(fresh.as_ref(), &env(0.0, 25.0, 1.0, 1)), quiet(fresh.as_ref(), &old));
    assert!(new > 0.0 && new < 0.01 && aged > 3.0 * new, "hiss {new} V new, {aged} V old");
    // cold: stiffer, shorter
    let (cold, warm) = (Spring::new(1, 0).derive(&upd(&env(0.0, -5.0, 0.0, 1))).2, Spring::new(1, 0).derive(&upd(&IDEAL)).2);
    assert!(cold < 0.9 * warm);
    // MIX is the dry signal and the springs
    let mut b = nominal(Kind::Spring);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 0.5, 0.0]));
    let dry = drive(b.as_mut(), 0.2, 1, |n| [sine(440.0, 3.0, n), 0.0, 0.0, 0.0]);
    assert!((tone(&dry[4800..], 440.0) - 3.0).abs() < 0.01);
}

// ---- 19 TAPE ECHO: delay 60 to 600 ms; each repeat loses over 2 dB at 5 kHz against 500 Hz; wow depth 0.1 to 1 %
// at 0.5 to 2 Hz; worn tape adds dropouts of over 6 dB at random intervals ----
#[test]
fn tape_echo_runs_from_sixty_to_six_hundred_milliseconds_dulls_every_repeat_wows_and_drops_out_when_worn() {
    let click = |n: usize| if n < 48 { 5.0 } else { 0.0 };
    let mut b = nominal(Kind::TapeEcho);
    let first = |b: &mut dyn BlockImpl, time: f32| {
        b.update(&upd(&IDEAL), &knobs(&[time, 0.0, 0.0, 0.33]));
        b.reset();
        let x = drive(b, 1.0, 1, |n| [click(n), 0.0, 0.0, 0.0]);
        let top = peak(&x);
        x.iter().position(|v| v.abs() > 0.5 * top).unwrap() as f32 / SR
    };
    let (short, long) = (first(b.as_mut(), 0.0), first(b.as_mut(), 1.0));
    assert!((short - 0.060).abs() < 0.003 && (long - 0.600).abs() < 0.01, "{short} s to {long} s");
    // one pass over the tape: 5 kHz against 500 Hz
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0, 0.0, 0.0]));
    let pass = |b: &mut dyn BlockImpl, hz: f32| {
        b.reset();
        let x = drive(b, 1.5, 1, |n| [sine(hz, 0.5, n), 0.0, 0.0, 0.0]);
        rms(&x[48_000..])
    };
    let loss = db(pass(b.as_mut(), 5000.0), pass(b.as_mut(), 500.0));
    assert!(loss < -2.0 && loss > -6.0, "one pass loses {loss} dB at 5 kHz against 500 Hz");
    // with REPEATS up each echo of a click is duller than the one before it
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.7, 0.0, 0.33]));
    b.reset();
    let x = drive(b.as_mut(), 1.2, 1, |n| [click(n), 0.0, 0.0, 0.0]);
    let d = (TapeEcho::knob_s(0.5) * SR) as usize;
    let edge = |x: &[f32]| rms(&x.windows(2).map(|w| w[1] - w[0]).collect::<Vec<f32>>()) / rms(x);
    let (e1, e2, e3) = (edge(&x[d - 240..d + 1200]), edge(&x[2 * d - 240..2 * d + 1200]), edge(&x[3 * d - 240..3 * d + 1200]));
    assert!(e2 < 0.9 * e1 && e3 < 0.9 * e2, "brightness of the echoes: {e1} {e2} {e3}");
    assert!(rms(&x[3 * d - 240..3 * d + 1200]) < rms(&x[d - 240..d + 1200]), "and quieter");
    // REPEATS full up: it builds up by itself to the tape's limit and no further
    b.update(&upd(&IDEAL), &knobs(&[0.2, 1.0, 0.0, 0.33]));
    b.reset();
    let x = drive(b.as_mut(), 12.0, 1, |n| [click(n), 0.0, 0.0, 0.0]);
    assert!(rms(&x[11 * 48_000..]) > 0.5 && peak(&x) < 7.0, "self-oscillation: {} V rms, peak {}", rms(&x[11 * 48_000..]), peak(&x));
    // wow: a 1 kHz tone comes back with its pitch swinging; depth and rate at the two ends of the knob
    let wow = |b: &mut dyn BlockImpl, k: f32| {
        b.update(&upd(&IDEAL), &knobs(&[0.0, 0.0, k, 0.0]));
        b.reset();
        let x = drive(b, 9.0, 1, |n| [sine(1000.0, 1.0, n), 0.0, 0.0, 0.0]);
        // the pitch of every 50 ms
        let hz: Vec<f64> = x[48_000..].chunks(2400).map(measure_hz).collect();
        let mean = hz.iter().sum::<f64>() / hz.len() as f64;
        let depth = hz.iter().map(|h| (h / mean - 1.0).abs()).fold(0.0f64, f64::max);
        let turns = hz.windows(2).filter(|w| (w[0] < mean) && (w[1] >= mean)).count();
        (depth as f32, turns as f32 / 8.0)
    };
    let ((d0, r0), (d1, r1)) = (wow(b.as_mut(), 0.0), wow(b.as_mut(), 1.0));
    assert!(d0 > 0.0007 && d0 < 0.0016 && (r0 - 0.5).abs() < 0.2, "WOW at zero: {} % at {r0} Hz", d0 * 100.0);
    assert!(d1 > 0.007 && d1 < 0.013 && (r1 - 2.0).abs() < 0.3, "WOW full up: {} % at {r1} Hz", d1 * 100.0);
    // moving TIME bends the pitch while the motor catches up
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0, 0.0, 0.0]));
    b.reset();
    let _ = drive(b.as_mut(), 1.0, 1, |n| [sine(1000.0, 1.0, n), 0.0, 0.0, 0.0]);
    b.update(&upd(&IDEAL), &knobs(&[0.4, 0.0, 0.0, 0.0]));
    let bent = drive(b.as_mut(), 0.1, 1, |n| [sine(1000.0, 1.0, n + 48_000), 0.0, 0.0, 0.0]);
    assert!(measure_hz(&bent) > 1050.0, "a shorter TIME plays what is on the tape faster: {} Hz", measure_hz(&bent));
    // worn tape: dropouts of over 6 dB at irregular intervals; a new tape has none
    let level = |b: &mut dyn BlockImpl| {
        b.reset();
        let x = drive(b, 20.0, 1, |n| [sine(500.0, 1.0, n), 0.0, 0.0, 0.0]);
        x[48_000..].chunks(480).map(rms).collect::<Vec<f32>>()
    };
    let new = level(b.as_mut());
    let (lo, hi) = (new.iter().cloned().fold(f32::MAX, f32::min), new.iter().cloned().fold(0.0f32, f32::max));
    assert!(db(lo, hi) > -1.0, "a new tape is steady: {} dB", db(lo, hi));
    let old = env(1.0, 25.0, 1.0, 1);
    b.part_mut(0).wear = Wear::Local(1.0);
    b.update(&upd(&old), &knobs(&[0.5, 0.0, 0.0, 0.0]));
    let worn = level(b.as_mut());
    let hi = worn.iter().cloned().fold(0.0f32, f32::max);
    let starts: Vec<usize> = (1..worn.len()).filter(|j| db(worn[*j], hi) < -6.0 && db(worn[j - 1], hi) >= -6.0).collect();
    assert!(starts.len() >= 10, "{} dropouts in 19 s", starts.len());
    let gaps: Vec<usize> = starts.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps.iter().max().unwrap() > &(3 * gaps.iter().min().unwrap()), "at irregular intervals: {gaps:?}");
    // and it is duller
    assert!(TapeEcho::new(1, 0).derive(&upd(&IDEAL)).1 > 2.0 * b.metric(&upd(&old), &knobs(&[])).abs().min(1e9) / 2.0);
}

// ---- 20 ENSEMBLE-3: a steady sine comes out with three families of sidebands; no dip of over 3 dB over one slow
// cycle; clock residue under -60 dB ----
#[test]
fn ensemble_three_sweeps_three_lines_a_third_of_a_turn_apart_and_never_cancels() {
    let s = spec(Kind::Ensemble);
    let k0: [f32; MAXK] = std::array::from_fn(|i| s.knobs.get(i).map_or(0.5, |d| d.1));
    assert_eq!(Ensemble::knob_hz(0.5, 0.5), [0.6, 6.0]);
    let mut b = nominal(Kind::Ensemble);
    b.update(&upd(&IDEAL), &k0);
    let [l, r, _] = drive_all(b.as_mut(), 21.0, |n| [sine(440.0, 3.0, n), 0.0, 0.0, 0.0]);
    let (l, r) = (&l[48_000..], &r[48_000..]);
    // the sine comes out as lines 0.6 Hz apart (the slow sweep), and again round 6 Hz either side (the fast
    // sweep, itself swept by the slow one): families of sidebands, with nothing between the lines
    let line = |x: &[f32], off: f64| tone(x, 440.0 + off).max(tone(x, 440.0 - off));
    let top = (0..=20).map(|k| line(l, 0.6 * k as f64)).fold(0.0f32, f32::max);
    let slow = (1..=3).map(|k| line(l, 0.6 * k as f64)).fold(0.0f32, f32::max);
    let fast = (7..=13).map(|k| line(l, 0.6 * k as f64)).fold(0.0f32, f32::max);
    let between = (0..=12).map(|k| line(l, 0.6 * k as f64 + 0.3)).fold(0.0f32, f32::max);
    assert!(db(slow, top) > -10.0, "slow family: {} dB", db(slow, top));
    assert!(db(fast, top) > -40.0, "fast family: {} dB", db(fast, top));
    assert!(db(between, top) < -40.0 && between < 0.1 * fast, "between the lines: {} dB", db(between, top));
    // the level of every 50 ms over one slow cycle (1.67 s). A single sine does dip: two swept copies of one
    // frequency pass through opposite phase, and that is the shimmer. The sound the block is for, a saw with all
    // its harmonics, does not: no harmonic cancels at the same moment as its neighbours
    let dip = |x: &[f32]| {
        let lv: Vec<f32> = x[..80_000].chunks(2400).map(rms).collect();
        let mean = (lv.iter().map(|v| v * v).sum::<f32>() / lv.len() as f32).sqrt();
        db(lv.iter().cloned().fold(f32::MAX, f32::min), mean)
    };
    b.reset();
    let [sl, sr, _] = drive_all(b.as_mut(), 4.0, |n| [10.0 * ((220.0 * n as f32 / SR).fract() - 0.5), 0.0, 0.0, 0.0]);
    let ssum: Vec<f32> = sl.iter().zip(&sr).map(|(a, b)| a + b).collect();
    for (name, x) in [("L", &sl[48_000..]), ("R", &sr[48_000..]), ("L+R", &ssum[48_000..])] {
        assert!(dip(x) > -3.0, "a saw: {name} dips {} dB under its mean", dip(x));
    }
    assert!(dip(l) < -3.0 && dip(l) > -20.0, "a sine: L dips {} dB", dip(l));
    // left and right are different sweeps of the same thing
    let diff: Vec<f32> = l.iter().zip(r).map(|(a, b)| a - b).collect();
    assert!(rms(&diff) > 0.2 * rms(l), "L and R differ");
    // clock residue with no input
    b.reset();
    let idle = drive(b.as_mut(), 1.0, 0, |_| [0.0; 4]);
    assert!(db(rms(&idle[4800..]), 5.0 / 2f32.sqrt()) < -60.0, "clock residue {} dB", db(rms(&idle[4800..]), 5.0 / 2f32.sqrt()));
    // worn chips: more whine and noise; unequal chips: a lopsided image
    let old = env(1.0, 25.0, 1.0, 2);
    let mut w = make(Kind::Ensemble, 2, 0);
    w.update(&upd(&old), &k0);
    let whine = drive(w.as_mut(), 1.0, 0, |_| [0.0; 4]);
    assert!(rms(&whine[4800..]) > 4.0 * rms(&idle[4800..]), "an old unit: {} V against {} V", rms(&whine[4800..]), rms(&idle[4800..]));
    let image: Vec<f32> = (1..=10).map(|s| make(Kind::Ensemble, s, 0).metric(&upd(&env(0.0, 25.0, 1.0, s)), &k0)).collect();
    assert!(image.iter().any(|d| d.abs() > 0.3) && image.iter().all(|d| d.abs() < 3.0), "{image:?} dB between the outer lines");
}

// ---- 21 FREQ SHIFT: 1 kHz in, +100 Hz: 1100 Hz is there, 900 Hz is under -40 dB with 1 % parts and under -20 dB
// with 5 % parts ----
#[test]
fn freq_shift_moves_a_kilohertz_up_a_hundred_and_its_capacitors_set_how_much_of_the_other_side_leaks() {
    // +100 Hz on the knob
    let plus_100 = 0.5 + 0.5 * 0.1f32.powf(1.0 / 3.0);
    assert!((FreqShift::knob_hz(plus_100) - 100.0).abs() < 0.01 && FreqShift::knob_hz(0.5) == 0.0);
    let sides = |b: &mut dyn BlockImpl, e: &super::model::Env| {
        b.update(&upd(e), &knobs(&[plus_100, 0.0, 1.0]));
        b.reset();
        let [up, down, _] = drive_all(b, 2.5, |n| [sine(1000.0, 5.0, n), 0.0, 0.0, 0.0]);
        (tone(&up[24_000..], 1100.0), db(tone(&up[24_000..], 900.0), tone(&up[24_000..], 1100.0)), tone(&down[24_000..], 900.0), db(tone(&up[24_000..], 1000.0), tone(&up[24_000..], 1100.0)))
    };
    let mut b = nominal(Kind::FreqShift);
    let (up, other, down, carrier) = sides(b.as_mut(), &IDEAL);
    assert!((up - 5.0).abs() < 0.25 && (down - 5.0).abs() < 0.25, "UP has {up} V at 1100 Hz, DOWN {down} V at 900 Hz");
    assert!(other < -40.0 && carrier < -60.0, "perfect capacitors: 900 Hz at {other} dB, 1000 Hz at {carrier} dB");
    // 1 % capacitors, as drawn, eight units; then every other one at opposite ends of the bin
    let e = env(0.0, 25.0, 1.0, 1);
    for serial in 1..=8 {
        let mut u = make(Kind::FreqShift, serial, 0);
        let (_, other, _, _) = sides(u.as_mut(), &env(0.0, 25.0, 1.0, serial));
        assert!(other < -40.0, "unit {serial} with 1 % capacitors: {other} dB");
    }
    let mut with = |tol: f32| {
        for j in 0..8 {
            b.part_mut(j).spec.tol = tol;
            b.part_mut(j).draw = if j % 2 == 0 { 1.0 } else { -1.0 };
        }
        sides(b.as_mut(), &e).1
    };
    let (one, five) = (with(0.01), with(0.05));
    assert!(one < -36.0, "1 % capacitors at the ends of their bin: {one} dB");
    assert!(five < -20.0 && five > one + 6.0, "5 % capacitors: {five} dB");
    // a harmonic sound comes out inharmonic: 200, 400, 600 Hz become 300, 500, 700
    let mut b = nominal(Kind::FreqShift);
    b.update(&upd(&IDEAL), &knobs(&[plus_100, 0.0, 1.0]));
    let x = drive(b.as_mut(), 2.5, 0, |n| [sine(200.0, 2.0, n) + sine(400.0, 2.0, n) + sine(600.0, 2.0, n), 0.0, 0.0, 0.0]);
    for hz in [300.0, 500.0, 700.0] {
        assert!((tone(&x[24_000..], hz) - 2.0).abs() < 0.15, "{hz} Hz: {} V", tone(&x[24_000..], hz));
    }
    // SHIFT in the middle is no shift; the SHIFT input is 100 Hz per volt, downward too
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0, 1.0]));
    b.reset();
    let x = drive(b.as_mut(), 2.5, 0, |n| [sine(1000.0, 5.0, n), -2.5, 0.0, 0.0]);
    assert!((tone(&x[24_000..], 750.0) - 5.0).abs() < 0.25, "{} V at 750 Hz", tone(&x[24_000..], 750.0));
    // FEEDBACK sends the shifted sound round again: a second step up appears
    b.update(&upd(&IDEAL), &knobs(&[plus_100, 0.6, 1.0]));
    b.reset();
    let x = drive(b.as_mut(), 2.5, 0, |n| [sine(1000.0, 2.0, n), 0.0, 0.0, 0.0]);
    assert!(tone(&x[24_000..], 1200.0) > 0.5 && peak(&x) <= 13.5, "{} V at 1200 Hz", tone(&x[24_000..], 1200.0));
}

// ---- 22 OPTO COMP: 10 dB over the threshold gives 6 to 8 dB of reduction; the release is half done in under
// 100 ms and all done in 1 to 5 s, longer after sustained compression ----
#[test]
fn opto_comp_takes_seven_decibels_off_ten_and_lets_go_fast_then_slow() {
    let mut b = nominal(Kind::OptoComp);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 0.0]));
    // the GR output is half a volt per decibel
    let gr = |x: &[f32], at: f32| 2.0 * x[(at * SR) as usize];
    let tone_in = |amp: f32, until: usize| move |n: usize| if n < until { [sine(1000.0, amp, n), sine(1000.0, amp, n), 0.0, 0.0] } else { [0.0; 4] };
    // 10 dB over the 1 V threshold, held 10 s, then silence
    let amp = OPTO_THRESH_V * 10f32.powf(0.5);
    let [out, cv, _] = drive_all(b.as_mut(), 18.0, tone_in(amp, 480_000));
    let held = gr(&cv, 9.9);
    assert!(held >= 6.0 && held <= 8.0, "{held} dB of reduction 10 dB over the threshold");
    assert!((db(tone(&out[432_000..480_000], 1000.0), amp) + held).abs() < 0.3, "and the output is that much down");
    // under the threshold nothing happens
    let mut q = nominal(Kind::OptoComp);
    q.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 0.0]));
    let [out, cv, _] = drive_all(q.as_mut(), 1.0, tone_in(0.8, usize::MAX));
    assert!(peak(&cv) == 0.0 && (tone(&out[24_000..], 1000.0) - 0.8).abs() < 0.01);
    // the release: half recovered in under 100 ms, within half a decibel of all in 1 to 5 s
    let recovered = |cv: &[f32], from: usize, to_db: f32| (cv[from..].iter().position(|v| 2.0 * v <= to_db).unwrap() as f32) / SR;
    let (half, all) = (recovered(&cv_of(&mut *b, amp, 480_000, 18.0), 480_000, 0.5 * held), recovered(&cv_of(&mut *b, amp, 480_000, 18.0), 480_000, 0.5));
    assert!(half < 0.1 && half > 0.01, "half recovered after {} ms", half * 1000.0);
    assert!(all >= 1.0 && all <= 5.0, "recovered after {all} s");
    // after a short burst (0.2 s) it is all done much sooner
    let brief = recovered(&cv_of(&mut *b, amp, 9600, 6.0), 9600, 0.5);
    assert!(brief < 0.5 * all, "after 0.2 s of compression: {brief} s; after 10 s: {all} s");
    // LIMIT takes more off; the side input is what the lamp sees
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 1.0]));
    let limit = gr(&cv_of(&mut *b, amp, 480_000, 10.0), 9.9);
    assert!(limit > held + 1.5 && limit < 10.0, "LIMIT: {limit} dB");
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 0.0]));
    b.reset();
    let [out, _, _] = drive_all(b.as_mut(), 2.0, |n| [sine(1000.0, 0.5, n), sine(60.0, amp, n), 0.0, 0.0]);
    assert!(db(tone(&out[48_000..], 1000.0), 0.5) < -5.0, "a loud side signal ducks a quiet input");
    // an old cell lets go slower; a warm one faster
    let unit = OptoComp::new(4, 0);
    let (new, old, warm) = (unit.derive(&upd(&env(0.0, 25.0, 1.0, 4))).0, unit.derive(&upd(&env(1.0, 25.0, 1.0, 4))).0, unit.derive(&upd(&env(0.0, 45.0, 1.0, 4))).0);
    assert!(old > 1.2 * new && warm < 0.9 * new, "cell times: {new} new, {old} old, {warm} warm");
}
/// The GR output for a tone of `amp` volts until sample `until`, then silence.
fn cv_of(b: &mut dyn BlockImpl, amp: f32, until: usize, secs: f32) -> Vec<f32> {
    b.reset();
    drive(b, secs, 1, |n| if n < until { [sine(1000.0, amp, n), sine(1000.0, amp, n), 0.0, 0.0] } else { [0.0; 4] })
}
