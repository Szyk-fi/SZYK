//! Catalogue blocks 56 to 60 (effects and modulators), each with its acceptance test from the catalogue. Every number
//! is a measurement of the model on a desktop, never of a real unit and never by ear.
use super::blocks::*;
use super::blocks12::*;
use super::blocks5_tests::*;
use super::blocks9_tests::{kfor, up_cross};
use super::model::Wear;

/// A real unit of `kind` (serial 1) with every part exact but still worn by the env's age.
pub(super) fn exact(kind: Kind) -> Box<dyn BlockImpl> {
    let mut b = make(kind, 1, 0);
    for j in 0..b.part_count() {
        let p = b.part(j).ideal();
        *b.part_mut(j) = p;
        b.part_mut(j).wear = Wear::Inherit;
    }
    b
}
/// The indices of the local extrema of `x` (maxima when `max`) inside +-`w` samples, those with at least `prom` over the
/// window's other end only.
fn extrema(x: &[f32], w: usize, max: bool, prom: f32) -> Vec<usize> {
    let mut r: Vec<usize> = vec![];
    for n in w..x.len() - w {
        let win = &x[n - w..=n + w];
        let (hi, lo) = (win.iter().cloned().fold(f32::MIN, f32::max), win.iter().cloned().fold(f32::MAX, f32::min));
        let ok = if max { x[n] >= hi && hi - lo > prom } else { x[n] <= lo && hi - lo > prom };
        if ok && r.last().map_or(true, |&l| n - l > w) {
            r.push(n);
        }
    }
    r
}
fn noise(n: usize) -> f32 {
    let mut s = (n as u32).wrapping_mul(2_654_435_761).wrapping_add(12345);
    s ^= s >> 15;
    s = s.wrapping_mul(2_246_822_519);
    s ^= s >> 13;
    (s as f32 / u32::MAX as f32) * 2.0 - 1.0
}

// ---- 56 VIBE-4 ----
#[test]
fn vibe4_sweeps_lopsidedly_with_unevenly_spaced_notches_and_an_old_lamp_is_dimmer_and_slower() {
    let run = |b: &mut dyn BlockImpl| {
        let l = drive_all(b, 8.0, |_| [0.0; 4])[1].clone();
        let x = &l[48_000..];
        let (hi, lo) = (extrema(x, 4000, true, 0.5), extrema(x, 4000, false, 0.5));
        assert!(hi.len() >= 3 && lo.len() >= 3, "{} maxima, {} minima", hi.len(), lo.len());
        // rise: from a minimum to the next maximum; fall: from a maximum to the next minimum
        let mean = |a: &[usize], b: &[usize]| {
            let d: Vec<f32> = a.iter().filter_map(|&i| b.iter().find(|&&j| j > i).map(|&j| (j - i) as f32)).collect();
            d.iter().sum::<f32>() / d.len() as f32 / SR
        };
        (mean(&lo, &hi), mean(&hi, &lo), peak(x))
    };
    let mut b = nominal(Kind::Vibe4);
    b.update(&upd(&IDEAL), &knobs(&[kfor(2.0, VIBE_HZ[0], VIBE_HZ[1]), 0.6, 0.0]));
    let (rise, fall, pk) = run(b.as_mut());
    eprintln!("vibe4: rise {rise} s, fall {fall} s, lamp peak {pk} V");
    assert!((rise - fall).abs() / rise.max(fall) > 0.3, "rise {rise} s, fall {fall} s");
    // the notches at a frozen lamp: the stages' corners are not an even spread
    let mut b = nominal(Kind::Vibe4);
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.6, 0.0]));
    let fs: Vec<f32> = (0..70).map(|j| 100.0 * (12_000.0f32 / 100.0).powf(j as f32 / 69.0)).collect();
    let g: Vec<f32> = fs
        .iter()
        .map(|&f| {
            b.reset();
            let y = drive(b.as_mut(), 0.7, 0, |n| [sine(f, 1.0, n), -20.0, 0.0, 0.0]);
            tone(&y[(0.5 * SR) as usize..], f as f64)
        })
        .collect();
    let notch: Vec<f32> = (1..g.len() - 1).filter(|&j| g[j] < g[j - 1] && g[j] < g[j + 1] && g[j] < 0.3).map(|j| fs[j].ln()).collect();
    assert!(notch.len() >= 3, "{} notches", notch.len());
    let sp: Vec<f32> = notch.windows(2).map(|w| w[1] - w[0]).collect();
    let (smin, smax) = (sp.iter().cloned().fold(f32::MAX, f32::min), sp.iter().cloned().fold(f32::MIN, f32::max));
    eprintln!("vibe4: {} notches, log spacing {:?}", notch.len(), sp);
    assert!(smax / smin > 1.1, "notch spacing {smax} / {smin}");
    // an old lamp
    let old = |age: f32| {
        let mut b = exact(Kind::Vibe4);
        b.update(&upd(&env(age, 25.0, 0.0, 1)), &knobs(&[kfor(2.0, VIBE_HZ[0], VIBE_HZ[1]), 0.6, 0.0]));
        run(b.as_mut())
    };
    let (r0, _, p0) = old(0.0);
    let (r1, _, p1) = old(1.0);
    assert!(p1 < 0.85 * p0 && r1 > 1.02 * r0, "peak {p0} -> {p1}, rise {r0} -> {r1}");
    let u = Vibe4::new(1, 0);
    assert!(u.metric(&upd(&env(1.0, 25.0, 0.0, 1)), &knobs(&[0.5; 3])) > u.metric(&upd(&IDEAL), &knobs(&[0.5; 3])));
}

// ---- 57 ROTARY ----
fn rates(y: &[f32], t0: f32) -> Vec<(f32, f32)> {
    let k = 1.0 - (-1.0 / (0.012 * SR)).exp();
    let mut e = 0.0f32;
    let env: Vec<f32> = y.iter().map(|v| { e += (v.abs() - e) * k; e }).collect();
    let pk = extrema(&env, (0.04 * SR) as usize, true, 0.02);
    pk.windows(2).filter(|w| w[0] as f32 / SR >= t0).map(|w| ((w[1] as f32 + w[0] as f32) / 2.0 / SR, SR / (w[1] - w[0]) as f32)).collect()
}
#[test]
fn rotary_ramps_the_horn_in_about_a_second_the_drum_in_about_four_and_a_half_and_tops_out_near_six_and_a_half_hertz() {
    let go = |tone_hz: f32| {
        let mut b = nominal(Kind::Rotary);
        b.update(&upd(&IDEAL), &knobs(&[0.0, 0.5, 0.3, 0.3]));
        let y = drive(b.as_mut(), 30.0, 0, |n| [sine(tone_hz, 2.0, n), if n as f32 / SR < 6.0 { 0.0 } else { 10.0 }, 0.0, 0.0]);
        let r = rates(&y, 0.0);
        r
    };
    // the first time the measured rate stays at nine tenths of the way from the slow speed (the model's constant) to the
    // fast one; the slow speed itself is too slow for a peak counter to read well
    let reach = |r: &[(f32, f32)], lo: f32, hi: f32| {
        let goal = lo + 0.9 * (hi - lo);
        r.windows(2).find(|w| w[0].0 > 6.0 && w[0].1 >= goal && w[1].1 >= goal).map(|w| w[0].0 - 6.0).unwrap_or(99.0)
    };
    let horn = go(4000.0);
    let hfast = { let v: Vec<f32> = horn.iter().filter(|x| x.0 > 16.0).map(|x| x.1).collect(); v.iter().sum::<f32>() / v.len() as f32 };
    let hslow = ROT_HORN_HZ[0];
    let th = reach(&horn, hslow, hfast);
    eprintln!("rotary horn: slow {hslow} Hz, fast {hfast} Hz, 90 % at {th} s");
    assert!((6.0..7.0).contains(&hfast), "fast horn {hfast} Hz");
    assert!((0.7..1.6).contains(&th), "horn ramp {th} s");
    let drum = go(120.0);
    let dfast = { let v: Vec<f32> = drum.iter().filter(|x| x.0 > 24.0).map(|x| x.1).collect(); v.iter().sum::<f32>() / v.len() as f32 };
    let dslow = ROT_DRUM_HZ[0];
    let td = reach(&drum, dslow, dfast);
    eprintln!("rotary drum: slow {dslow} Hz, fast {dfast} Hz, 90 % at {td} s");
    assert!((3.5..6.0).contains(&td), "drum ramp {td} s");
    // an old belt slips and tops out lower
    let top = |age: f32| {
        let mut b = exact(Kind::Rotary);
        b.update(&upd(&env(age, 25.0, 0.0, 1)), &knobs(&[1.0, 0.5, 0.3, 0.3]));
        let y = drive(b.as_mut(), 12.0, 0, |n| [sine(3000.0, 2.0, n), 0.0, 0.0, 0.0]);
        let r = rates(&y, 8.0);
        r.iter().map(|x| x.1).sum::<f32>() / r.len() as f32
    };
    assert!(top(1.0) < 0.97 * top(0.0), "{} -> {}", top(0.0), top(1.0));
}

// ---- 58 SPREAD ----
#[test]
fn spread_adds_back_to_the_input_and_decorrelates_the_sides_as_width_opens() {
    let run = |b: &mut dyn BlockImpl, w: f32| {
        b.update(&upd(&IDEAL), &knobs(&[w, 0.5]));
        let [l, r, _] = drive_all(b, 1.0, |n| [3.0 * noise(n), 0.0, 0.0, 0.0]);
        (l, r)
    };
    let x: Vec<f32> = (0..48_000).map(|n| 3.0 * noise(n)).collect();
    let mut b = nominal(Kind::Spread);
    for w in [0.0, 0.5, 1.0] {
        let (l, r) = run(b.as_mut(), w);
        let s: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a + b).collect();
        let d = db(rms(&s[4800..]), rms(&x[4800..]));
        let cor = l[4800..].iter().zip(&r[4800..]).map(|(a, b)| a * b).sum::<f32>() / (rms(&l[4800..]) * rms(&r[4800..]) * (l.len() - 4800) as f32);
        eprintln!("spread width {w}: L+R {d} dB re the input, correlation {cor}");
        assert!(d.abs() < 0.5, "L+R {d} dB");
        if w == 0.0 {
            assert!(cor > 0.999);
        }
        if w == 1.0 {
            assert!(cor < 0.3, "correlation {cor}");
        }
    }
    // the real unit: capacitor tolerance tilts the image
    let mut u = make(Kind::Spread, 3, 0);
    u.update(&upd(&IDEAL), &knobs(&[0.0, 0.5]));
    let [l, r, _] = drive_all(u.as_mut(), 0.5, |n| [3.0 * noise(n), 0.0, 0.0, 0.0]);
    let tilt = db(rms(&l[4800..]), rms(&r[4800..]));
    assert!(tilt.abs() < 0.5, "tilt {tilt} dB");
}

// ---- 59 TRAPEZOID ----
#[test]
fn trapezoid_cycles_in_the_sum_of_its_segments_waits_for_a_trigger_at_manual_and_leaks_on_long_times() {
    let period = |ks: [f32; 4], secs: f32| {
        let mut b = nominal(Kind::Trapezoid);
        b.update(&upd(&IDEAL), &knobs(&ks));
        let y = drive(b.as_mut(), secs, 0, |_| [0.0; 4]);
        let c = up_cross(&y, 5.0);
        assert!(c.len() >= 3, "{} cycles", c.len());
        (c[2] - c[1]) / SR
    };
    let k = |s: f32| kfor(s, TRAP_S[0], TRAP_S[1]).clamp(0.0, 1.0);
    let table = [([0.0; 4], 0.008, 0.3), ([k(0.1), k(0.2), k(0.3), k(0.4)], 1.0, 8.0), ([k(0.5), k(2.0), k(1.0), k(3.0)], 6.5, 40.0), ([k(10.0), k(0.002), k(10.0), k(0.002)], 20.004, 70.0)];
    for (ks, want, secs) in table {
        let p = period(ks, secs);
        eprintln!("trapezoid: period {p} s for {want} s");
        assert!((p / want - 1.0).abs() < 0.05, "period {p} s, wanted {want} s");
    }
    // the shortest and longest rise (10-90 % of 10 V)
    let rise = |kk: f32| {
        let mut b = nominal(Kind::Trapezoid);
        b.update(&upd(&IDEAL), &knobs(&[kk, 0.0, 0.0, 1.0]));
        let y = drive(b.as_mut(), 12.0, 0, |n| [if n < 4800 { 10.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
        (up_cross(&y, 9.0)[0] - up_cross(&y, 1.0)[0]) / SR / 0.8
    };
    assert!((rise(0.0) / 0.002 - 1.0).abs() < 0.1 && (rise(1.0) / 10.0 - 1.0).abs() < 0.05, "{} s and {} s", rise(0.0), rise(1.0));
    // manual: one trigger, one trapezoid
    let mut b = nominal(Kind::Trapezoid);
    b.update(&upd(&IDEAL), &knobs(&[k(0.1), k(0.1), k(0.1), 1.0]));
    let y = drive(b.as_mut(), 3.0, 0, |n| [if (4800..9600).contains(&n) { 10.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
    assert_eq!(up_cross(&y, 5.0).len(), 1);
    assert!(y[..4800].iter().all(|&v| v == 0.0));
    // a decay voltage shortens the decay
    let dec = |cv: f32| {
        let mut b = nominal(Kind::Trapezoid);
        b.update(&upd(&IDEAL), &knobs(&[0.0, 0.0, k(1.0), 1.0]));
        let y = drive(b.as_mut(), 3.0, 0, |n| [if n < 2400 { 10.0 } else { 0.0 }, cv, 0.0, 0.0]);
        let down: Vec<f32> = (1..y.len()).filter(|&n| y[n - 1] > 5.0 && y[n] <= 5.0).map(|n| n as f32).collect();
        down[0]
    };
    assert!(dec(10.0) < 0.25 * dec(0.0), "{} against {}", dec(10.0), dec(0.0));
    // old capacitors leak: the longest segments come up short
    let long = |age: f32| {
        let mut b = exact(Kind::Trapezoid);
        b.update(&upd(&env(age, 25.0, 0.0, 1)), &knobs(&[1.0, 0.0, 0.0, 1.0]));
        let y = drive(b.as_mut(), 12.0, 0, |n| [if n < 4800 { 10.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
        up_cross(&y, 9.0)[0] / SR
    };
    assert!(long(1.0) < 0.9 * long(0.0), "{} s -> {} s", long(0.0), long(1.0));
}

// ---- 60 QUADRATURE ----
#[test]
fn quadrature_holds_ninety_degrees_under_one_percent_distortion_and_matched_levels() {
    let run = |b: &mut dyn BlockImpl, hz: f32, range: f32| {
        b.update(&upd(&IDEAL), &knobs(&[kfor(hz, QUAD_HZ[1][0], QUAD_HZ[1][1]), range, 0.5]));
        let [s, c, i] = drive_all(b, 1.5, |_| [0.0; 4]);
        (s[24_000..].to_vec(), c[24_000..].to_vec(), i[24_000..].to_vec())
    };
    for hz in [100.0, 1000.0, 5000.0] {
        let mut b = nominal(Kind::Quadrature);
        let (s, c, inv) = run(b.as_mut(), hz, 1.0);
        let f = measure_hz(&s);
        assert!((f / hz as f64 - 1.0).abs() < 0.01, "{f} Hz for {hz}");
        let cosphi = 2.0 * s.iter().zip(&c).map(|(a, b)| a * b).sum::<f32>() / s.len() as f32 / (rms(&s) * rms(&c) * 2.0);
        let err = cosphi.clamp(-1.0, 1.0).asin().to_degrees();
        let thd = tone(&s, 3.0 * hz as f64) / tone(&s, hz as f64);
        let match_db = db(rms(&s), rms(&c));
        eprintln!("quadrature {hz} Hz: phase error {err} deg, THD {} %, level match {match_db} dB", 100.0 * thd);
        assert!(err.abs() < 2.0 && thd < 0.01 && match_db.abs() < 0.3, "{err} deg, {thd}, {match_db} dB");
        assert!(s.iter().zip(&inv).all(|(a, b)| (a + b).abs() < 1e-4), "INV is the sine upside down");
        assert!((peak(&s) - 5.0).abs() < 0.3, "level {} at {hz} Hz", peak(&s));
    }
    // the rate voltage: one volt an octave
    let mut b = nominal(Kind::Quadrature);
    b.update(&upd(&IDEAL), &knobs(&[kfor(500.0, QUAD_HZ[1][0], QUAD_HZ[1][1]), 1.0, 0.5]));
    let s = drive(b.as_mut(), 1.5, 0, |_| [1.0, 0.0, 0.0, 0.0]);
    assert!((measure_hz(&s[24_000..]) / 1000.0 - 1.0).abs() < 0.01);
    // the slow range
    let mut b = nominal(Kind::Quadrature);
    b.update(&upd(&IDEAL), &knobs(&[kfor(2.0, QUAD_HZ[0][0], QUAD_HZ[0][1]), 0.0, 0.5]));
    let s = drive(b.as_mut(), 8.0, 0, |_| [0.0; 4]);
    assert!((up_cross(&s[48_000..], 0.0).len() as f32 / 7.0 - 2.0).abs() < 0.3);
    // an old, hot unit still stays in the spec, and the metric is the phase error
    let mut b = make(Kind::Quadrature, 2, 0);
    b.update(&upd(&env(1.0, 45.0, 1.0, 2)), &knobs(&[kfor(5000.0, QUAD_HZ[1][0], QUAD_HZ[1][1]), 1.0, 0.5]));
    let [s, c, _] = drive_all(b.as_mut(), 1.5, |_| [0.0; 4]);
    let (s, c) = (&s[24_000..], &c[24_000..]);
    let cosphi = 2.0 * s.iter().zip(c).map(|(a, b)| a * b).sum::<f32>() / s.len() as f32 / (rms(s) * rms(c) * 2.0);
    assert!(cosphi.asin().to_degrees().abs() < 3.0);
}
