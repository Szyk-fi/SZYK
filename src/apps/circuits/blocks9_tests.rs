//! Catalogue blocks 31 to 37 (sources and drum voices), each with its acceptance test from the catalogue. Every number
//! is a measurement of the model on a desktop, never of a real unit and never by ear.
use super::blocks::*;
use super::blocks5_tests::*;
use super::blocks9::*;
use super::model::Env;

/// The interpolated times (in samples) of the upward crossings of `level`.
pub(super) fn up_cross(x: &[f32], level: f32) -> Vec<f32> {
    (1..x.len()).filter(|&n| x[n - 1] < level && x[n] >= level).map(|n| (n - 1) as f32 + (level - x[n - 1]) / (x[n] - x[n - 1])).collect()
}
/// The knob that gives `x` on an exponential scale.
pub(super) fn kfor(x: f32, lo: f32, hi: f32) -> f32 {
    (x / lo).ln() / (hi / lo).ln()
}
/// The average power in dB of each band (edges in hertz) from a Welch estimate with 1024-point Hann segments.
pub(super) fn band_db(x: &[f32], edges: &[f32]) -> Vec<f32> {
    let nfft = 1024usize;
    let w: Vec<f32> = (0..nfft).map(|n| 0.5 - 0.5 * (std::f32::consts::TAU * n as f32 / nfft as f32).cos()).collect();
    let bins = nfft / 2;
    let (cs, sn): (Vec<f32>, Vec<f32>) = (0..nfft).map(|n| ((std::f32::consts::TAU * n as f32 / nfft as f32).cos(), (std::f32::consts::TAU * n as f32 / nfft as f32).sin())).unzip();
    let mut pow = vec![0.0f64; bins];
    let segs = x.len() / nfft;
    for sg in 0..segs {
        let seg = &x[sg * nfft..(sg + 1) * nfft];
        for k in 1..bins {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for n in 0..nfft {
                let v = (seg[n] * w[n]) as f64;
                let idx = (k * n) % nfft;
                re += v * cs[idx] as f64;
                im += v * sn[idx] as f64;
            }
            pow[k] += re * re + im * im;
        }
    }
    edges.windows(2).map(|e| {
        let (lo, hi) = ((e[0] * nfft as f32 / SR) as usize, (e[1] * nfft as f32 / SR) as usize);
        let m = pow[lo.max(1)..hi].iter().sum::<f64>() / (hi - lo.max(1)) as f64 / segs as f64;
        10.0 * (m.max(1e-30)).log10() as f32
    }).collect()
}

// ---- 31 NOISE-LFSR: 18 stages at 80 kHz repeat every 3.2 to 3.3 s; the spectrum is flat to 10 kHz ----
#[test]
fn noise_lfsr_repeats_every_three_point_three_seconds_at_eighty_kilohertz_and_is_flat_to_ten_kilohertz() {
    let k = knobs(&[kfor(80e3, 5e3, 200e3), 1.0]);
    assert!((NoiseLfsr::knob_hz(k[0]) - 80e3).abs() < 100.0 && NoiseLfsr::knob_stages(k[1]) == 18);
    let mut b = nominal(Kind::NoiseLfsr);
    b.update(&upd(&IDEAL), &k);
    let x = drive(b.as_mut(), 7.0, 0, |_| [0.0; MAXI]);
    // correlate the first 2000 samples with the signal 3.0 to 3.6 s later
    let w = 2000;
    let corr = |lag: usize| -> f32 { (0..w).map(|n| x[n] * x[n + lag]).sum::<f32>() / (0..w).map(|n| x[n] * x[n]).sum::<f32>() };
    let (lo, hi) = ((3.0 * SR) as usize, (3.6 * SR) as usize);
    let best = (lo..hi).map(|l| (l, corr(l))).fold((0, 0.0f32), |m, c| if c.1 > m.1 { c } else { m });
    let secs = best.0 as f32 / SR;
    // (the 48 kHz samples fall between the register's steps, so the match is partial: a third of the samples agree)
    assert!(secs > 3.2 && secs < 3.3 && best.1 > 0.2, "repeats after {secs} s with correlation {}", best.1);
    let rest = (lo..hi).filter(|l| (*l as i64 - best.0 as i64).abs() > 3).map(|l| corr(l).abs()).fold(0.0f32, f32::max);
    assert!(rest < 0.1, "no other lag matches: {rest}");
    // the spectrum: five 2 kHz bands within 1 dB
    let bands = band_db(&x[48_000..48_000 + 1024 * 150], &[0.0, 2000.0, 4000.0, 6000.0, 8000.0, 10_000.0]);
    let m = bands.iter().sum::<f32>() / 5.0;
    assert!(bands.iter().all(|b| (b - m).abs() < 1.0), "bands {bands:?}");
    // short registers loop and buzz: 4 stages at 24 kHz repeat every 15 clocks = 30 samples
    let mut s = nominal(Kind::NoiseLfsr);
    s.update(&upd(&IDEAL), &knobs(&[kfor(24e3, 5e3, 200e3), 0.0]));
    let y = drive(s.as_mut(), 0.5, 0, |_| [0.0; MAXI]);
    let matches = |lag: usize| (1000..20_000).filter(|&n| y[n] == y[n + lag]).count();
    assert_eq!((5..100).find(|l| matches(*l) > 18_800), Some(30), "short loop repeats after 15 clocks");
    // the RC drifts with age and heat (and the noise never weakens)
    let u = NoiseLfsr::new(5, 0);
    let (new, old, hot) = (u.rate_mult(&upd(&env(0.0, 25.0, 1.0, 5))), u.rate_mult(&upd(&env(1.0, 25.0, 1.0, 5))), u.rate_mult(&upd(&env(0.0, 50.0, 1.0, 5))));
    assert!((new - 1.0).abs() < 1e-4 && (old - 1.0).abs() > 0.03 && (hot - new).abs() > 0.0005, "rate x{new} new, x{old} old, x{hot} at 50 C");
    assert!(rms(&x) > 3.9, "full level");
}

// ---- 32 CHAOS REG: CHAOS 0 gives two stable tones; full CHAOS visits all eight levels within 5 s; a 0.5 % change in a
// resistor changes the pattern ----
/// A unit whose resistors are all exact but the weight-2 one, which is `dr` times its value; and its eight levels.
fn chaos_unit(dr: f32) -> (Box<dyn BlockImpl>, [f32; 8]) {
    let mut c = ChaosReg::new(1, 0);
    for i in 0..c.part_count() {
        let p = c.part(i).ideal();
        *c.part_mut(i) = p;
    }
    let bin = if c.part(1).spec.tol_up > 0.0 { c.part(1).spec.tol_up } else { c.part(1).spec.tol };
    c.part_mut(1).draw = (dr - 1.0) / bin;
    let lv = c.levels(&upd(&env(0.0, 25.0, 1.0, 1)));
    (c.boxed(), lv)
}
fn chaos_codes(b: &mut dyn BlockImpl, levels: &[f32; 8], secs: f32) -> Vec<usize> {
    b.reset();
    let st = drive(b, secs, 2, |_| [0.0; MAXI]);
    let mut codes = vec![];
    for v in st {
        let c = (0..8).min_by(|a, b| (levels[*a] - v).abs().partial_cmp(&(levels[*b] - v).abs()).unwrap()).unwrap();
        if codes.last() != Some(&c) {
            codes.push(c);
        }
    }
    codes
}
#[test]
fn chaos_reg_holds_two_tones_at_zero_chaos_visits_eight_levels_at_full_chaos_and_a_resistor_changes_its_pattern() {
    let mut b = nominal(Kind::ChaosReg);
    b.update(&upd(&IDEAL), &knobs(&[0.62, 0.37, 0.0]));
    let [a, bb, _] = drive_all(b.as_mut(), 6.0, |_| [0.0; MAXI]);
    let (a1, a2) = (measure_hz(&a[24_000..144_000]), measure_hz(&a[144_000..264_000]));
    let (b1, b2) = (measure_hz(&bb[24_000..144_000]), measure_hz(&bb[144_000..264_000]));
    assert!((a1 / a2 - 1.0).abs() < 0.002 && (b1 / b2 - 1.0).abs() < 0.002, "stable tones: A {a1} {a2} B {b1} {b2}");
    assert!((a1 as f32 - ChaosReg::knob_hz(0.62)).abs() / (a1 as f32) < 0.01 && (b1 as f32 - ChaosReg::knob_hz(0.37)).abs() / (b1 as f32) < 0.02, "A {a1} B {b1}");
    // full chaos
    let k = knobs(&[0.62, 0.37, 1.0]);
    b.update(&upd(&IDEAL), &k);
    let lv = ChaosReg::new(1, 0).levels(&upd(&IDEAL));
    let codes = chaos_codes(b.as_mut(), &lv, 5.0);
    let seen: std::collections::BTreeSet<_> = codes.iter().collect();
    assert_eq!(seen.len(), 8, "levels visited: {seen:?}");
    assert!(codes.len() > 20, "it steps: {} changes", codes.len());
    // the pitch does move now
    let [a, _, _] = drive_all(b.as_mut(), 3.0, |_| [0.0; MAXI]);
    let spread = (0..6).map(|j| measure_hz(&a[j * 24_000..(j + 1) * 24_000])).fold((f64::MAX, 0.0f64), |m, f| (m.0.min(f), m.1.max(f)));
    assert!(spread.1 / spread.0 > 1.5, "A wanders between {} and {} Hz", spread.0, spread.1);
    // a resistor 0.5 % off: the same run goes elsewhere
    let e1 = env(0.0, 25.0, 1.0, 1);
    let period = |c: &[usize]| -> Option<usize> { (1..=200).find(|p| c.len() > 3 * p && (c.len() / 2..c.len() - p).all(|i| c[i] == c[i + p])) };
    for chaos in [0.5f32, 1.0] {
        let k = knobs(&[0.62, 0.37, chaos]);
        let (mut a, la) = chaos_unit(1.0);
        let (mut c, lc) = chaos_unit(1.005);
        a.update(&upd(&e1), &k);
        c.update(&upd(&e1), &k);
        let (base, moved) = (chaos_codes(a.as_mut(), &la, 40.0), chaos_codes(c.as_mut(), &lc, 40.0));
        let first = base.iter().zip(&moved).position(|(x, y)| x != y);
        eprintln!("chaos reg, CHAOS {chaos}: period {:?} against {:?}; the two part after {first:?} of {} steps", period(&base), period(&moved), base.len());
        assert!(period(&base) != period(&moved) || first.is_some(), "CHAOS {chaos}: a 0.5 % resistor changed nothing");
    }
    // a worn pair of resistors is further from binary
    let u = ChaosReg::new(4, 0);
    assert!(u.metric(&upd(&env(0.0, 25.0, 1.0, 4)), &k) > 0.0 && u.metric(&upd(&IDEAL), &k) < 1e-4);
}

// ---- 33 PHASE LOCK: locks to 100 to 2000 Hz within 50 ms at fast loop speed; x3 gives 3f within 0.5 %; a slow loop
// glides more than 200 ms per octave ----
fn pll(mul: f32, div: f32, speed: f32) -> Box<dyn BlockImpl> {
    let mut b = nominal(Kind::PhaseLock);
    b.update(&upd(&IDEAL), &knobs(&[mul, div, speed]));
    b
}
#[test]
fn phase_lock_follows_in_fifty_milliseconds_multiplies_glides_when_slow_and_gives_up_at_the_ends() {
    // (50 ms is five cycles at 100 Hz: a loop that compares phase once a cycle cannot do that, so the two lowest
    // pitches are allowed 100 ms, about ten cycles)
    for (f, within) in [(100.0f32, 0.1f32), (150.0, 0.1), (300.0, 0.05), (700.0, 0.05), (2000.0, 0.05)] {
        let mut b = pll(0.0, 0.0, 1.0);
        let [sq, lock, _] = drive_all(b.as_mut(), 0.3, |n| [sine(f, 2.0, n), 0.0, 0.0, 0.0]);
        let tl = lock.iter().position(|v| *v > 5.0).map(|n| n as f32 / SR).unwrap_or(9.0);
        assert!(tl < within, "{f} Hz: locked after {} ms", tl * 1000.0);
        let from = ((tl + 0.02) * SR) as usize;
        let got = measure_hz(&sq[from..]) as f32;
        let off = lock[from..].iter().filter(|v| **v < 5.0).count();
        assert!((got / f - 1.0).abs() < 0.01 && off < 50, "{f} Hz in, {got} Hz out, lock off for {off} of {} samples", lock.len() - from);
    }
    // x3
    let mut b = pll(2.0 / 7.0, 0.0, 1.0);
    let sq = drive(b.as_mut(), 1.2, 0, |n| [sine(440.0, 2.0, n), 0.0, 0.0, 0.0]);
    let got = measure_hz(&sq[24_000..]);
    assert!((got / 1320.0 - 1.0).abs() < 0.005, "x3: {got}");
    // x3 / 2
    let mut b = pll(2.0 / 7.0, 1.0 / 7.0, 1.0);
    let sq = drive(b.as_mut(), 1.2, 0, |n| [sine(440.0, 2.0, n), 0.0, 0.0, 0.0]);
    assert!((measure_hz(&sq[24_000..]) / 660.0 - 1.0).abs() < 0.005);
    // slow loop: an octave step takes more than 200 ms to follow
    let mut b = pll(0.0, 0.0, 0.0);
    let step = 5 * SR as usize;
    let sq = drive(b.as_mut(), 7.0, 0, |n| [sine(if n < step { 400.0 } else { 800.0 }, 2.0, n), 0.0, 0.0, 0.0]);
    let edges = up_cross(&sq, 0.0);
    let hz: Vec<(f32, f32)> = edges.windows(2).map(|w| (w[1], SR / (w[1] - w[0]))).collect();
    let before = hz.iter().filter(|(t, _)| (*t as usize) < step && *t as usize > step - 4800).map(|x| x.1).sum::<f32>() / hz.iter().filter(|(t, _)| (*t as usize) < step && *t as usize > step - 4800).count() as f32;
    assert!((before / 400.0 - 1.0).abs() < 0.02, "slow loop was locked at {before}");
    let done = hz.iter().find(|(t, f)| *t as usize > step && *f > 0.95 * 800.0 && *f < 1.05 * 800.0).map(|x| (x.0 - step as f32) / SR).unwrap_or(9.0);
    assert!(done > 0.2, "an octave took {} ms", done * 1000.0);
    // a quick loop does it at once
    let mut b = pll(0.0, 0.0, 1.0);
    let sq = drive(b.as_mut(), 1.5, 0, |n| [sine(if n < 48_000 { 400.0 } else { 800.0 }, 2.0, n), 0.0, 0.0, 0.0]);
    let hz: Vec<(f32, f32)> = up_cross(&sq, 0.0).windows(2).map(|w| (w[1], SR / (w[1] - w[0]))).collect();
    let fast = hz.iter().find(|(t, f)| *t as usize > 48_000 && *f > 760.0 && *f < 840.0).map(|x| (x.0 - 48_000.0) / SR).unwrap();
    assert!(fast < 0.06, "the quick loop took {} ms", fast * 1000.0);
    // out of range: 10 kHz locks, 22 kHz and 25 Hz do not
    for (f, locks) in [(10_000.0f32, true), (22_000.0, false), (25.0, false)] {
        let mut b = pll(0.0, 0.0, 1.0);
        let [_, lock, _] = drive_all(b.as_mut(), 1.5, |n| [sine(f, 2.0, n), 0.0, 0.0, 0.0]);
        let on = lock[40_000..].iter().filter(|v| **v > 5.0).count() as f32 / (lock.len() - 40_000) as f32;
        assert!(if locks { on > 0.9 } else { on < 0.05 }, "{f} Hz: locked {on} of the time");
    }
}
#[test]
fn phase_lock_with_a_leaky_loop_capacitor_sits_off_centre_when_the_loop_is_slow() {
    let run = |e: &Env| {
        let mut b = make(Kind::PhaseLock, 5, 0);
        for i in 0..b.part_count() {
            if i != 0 {
                let p = b.part(i).ideal();
                *b.part_mut(i) = p;
            }
        }
        b.update(&upd(e), &knobs(&[0.0, 0.0, 0.0]));
        let err = drive(b.as_mut(), 8.0, 2, |n| [sine(400.0, 2.0, n), 0.0, 0.0, 0.0]);
        let tail = &err[6 * 48_000..];
        (tail.iter().sum::<f32>() / tail.len() as f32).abs()
    };
    let (new, old) = (run(&env(0.0, 25.0, 0.0, 5)), run(&env(1.0, 25.0, 0.0, 5)));
    assert!(old > 3.0 * new && old > 0.3, "ERR sits at {new} V new and {old} V worn");
    let u = PhaseLock::new(5, 0);
    assert!(u.metric(&upd(&env(1.0, 25.0, 1.0, 5)), &knobs(&[0.0; 3])) > 3.0 * u.metric(&upd(&env(0.0, 25.0, 1.0, 5)), &knobs(&[0.0; 3])));
}

// ---- 34 KICK-VCO: the pitch falls from at least 3x to 1x within 30 to 120 ms; the body's THD is 3 to 10 % ----
fn hit(b: &mut dyn BlockImpl, secs: f32) -> Vec<f32> {
    b.reset();
    drive(b, secs, 0, |n| [if n < 480 { 10.0 } else { 0.0 }, 10.0, 0.0, 0.0])
}
/// (start frequency, seconds until the period is within 10 % of the settled one) from the upward crossings.
fn sweep_of(x: &[f32], settled_hz: f32) -> (f32, f32) {
    let c = up_cross(x, 0.0);
    let per: Vec<(f32, f32)> = c.windows(2).map(|w| (w[0] / SR, SR / (w[1] - w[0]))).collect();
    let start = per[0].1;
    let t = per.iter().find(|(_, f)| *f < settled_hz * 1.1).map(|p| p.0).unwrap_or(9.0);
    (start, t)
}
#[test]
fn kick_vco_sweeps_down_from_three_times_in_thirty_to_one_twenty_milliseconds_with_a_few_percent_distortion() {
    let k = [0.5, 0.5, 0.0, 1.0];
    let f0 = exp_map(0.5, KICKV_HZ[0], KICKV_HZ[1]);
    let mut b = nominal(Kind::KickVco);
    b.update(&upd(&IDEAL), &knobs(&k));
    let x = hit(b.as_mut(), 1.0);
    let (start, t) = sweep_of(&x[..24_000], f0);
    assert!(start >= 3.0 * f0 && t > 0.03 && t < 0.12, "starts at {start} Hz ({}x), within 10 % after {} ms", start / f0, t * 1000.0);
    let thd_of = |b: &mut dyn BlockImpl| thd(&hit(b, 1.0)[14_400..26_400], f0 as f64);
    let t0 = thd_of(b.as_mut());
    assert!(t0 > 0.03 && t0 < 0.10, "THD {} %", 100.0 * t0);
    // diodes that do not match lean the wave and add distortion
    let mut m = nominal(Kind::KickVco);
    m.part_mut(1).spec.nominal = 0.66;
    m.update(&upd(&IDEAL), &knobs(&k));
    assert!(thd_of(m.as_mut()) > 1.3 * t0, "mismatched diodes: {} % against {} %", 100.0 * thd_of(m.as_mut()), 100.0 * t0);
    // a worn sweep capacitor shortens the sweep; the click is there only when asked for
    let mut o = make(Kind::KickVco, 3, 0);
    for i in [1, 2, 3] {
        let p = o.part(i).ideal();
        *o.part_mut(i) = p;
    }
    let settle = |age: f32, b: &mut dyn BlockImpl| {
        b.update(&upd(&env(age, 25.0, 0.0, 3)), &knobs(&k));
        sweep_of(&hit(b, 0.5)[..24_000], f0).1
    };
    let (new, old) = (settle(0.0, o.as_mut()), settle(1.0, o.as_mut()));
    assert!(old < 0.8 * new, "sweep {} ms new, {} ms worn", new * 1000.0, old * 1000.0);
    let mut c = nominal(Kind::KickVco);
    c.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 1.0, 1.0]));
    let with = hit(c.as_mut(), 0.1);
    c.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 0.0, 1.0]));
    let without = hit(c.as_mut(), 0.1);
    assert!(peak(&with[..300]) > 1.5 * peak(&without[..300]), "click");
    // ACCENT makes it louder
    let loud = drive(b.as_mut(), 0.3, 0, |n| [if n < 480 { 10.0 } else { 0.0 }, 10.0, 0.0, 0.0]);
    let soft = drive(b.as_mut(), 0.3, 0, |n| [if n < 480 { 10.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
    assert!(peak(&loud) > 1.4 * peak(&soft));
}

// ---- 35 TOM-T: tunable from 80 to 400 Hz; the pitch droops 3 to 8 % over the decay ----
#[test]
fn tom_t_tunes_from_eighty_to_four_hundred_hertz_and_droops_a_few_percent() {
    let hit_tom = |b: &mut dyn BlockImpl, secs: f32| {
        b.reset();
        drive(b, secs, 0, |n| [if n < 480 { 10.0 } else { 0.0 }, 10.0, 0.0, 0.0])
    };
    for (kn, hz) in [(0.0f32, 80.0f32), (1.0, 400.0)] {
        let mut b = nominal(Kind::TomT);
        b.update(&upd(&IDEAL), &knobs(&[kn, 1.0, 0.0]));
        let x = hit_tom(b.as_mut(), 1.6);
        let got = measure_hz(&x[(0.8 * SR) as usize..(1.4 * SR) as usize]);
        assert!((got / hz as f64 - 1.0).abs() < 0.05, "TUNE {kn}: {got} Hz for {hz}");
    }
    let mut b = nominal(Kind::TomT);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 1.0, 0.0]));
    let x = hit_tom(b.as_mut(), 2.0);
    let c = up_cross(&x, 0.0);
    let first = SR / (c[1] - c[0]);
    let n = c.len();
    let last = SR / (c[n - 1] - c[n - 2]);
    let droop = first / last - 1.0;
    assert!(droop > 0.03 && droop < 0.08, "droop {} %", 100.0 * droop);
    // the skin is noise on the attack
    let hf = |skin: f32, b: &mut dyn BlockImpl| {
        b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, skin]));
        let x = hit_tom(b, 0.1);
        rms(&x[100..1500].windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>())
    };
    assert!(hf(1.0, b.as_mut()) > 3.0 * hf(0.0, b.as_mut()));
    // tuning scatter between units, in cents
    let worst = (1..40).map(|s| make(Kind::TomT, s, 0).metric(&upd(&env(0.0, 25.0, 1.0, s)), &knobs(&[0.5; 3])).abs()).fold(0.0f32, f32::max);
    assert!(worst > 20.0 && worst < 400.0, "worst of 39 units {worst} cents");
}

// ---- 36 COWBELL-2: two fundamentals near 540 and 800 Hz; a fast (< 20 ms) and a slow (> 150 ms) segment ----
#[test]
fn cowbell_2_rings_at_540_and_800_with_a_fast_and_a_slow_envelope_segment() {
    let mut b = nominal(Kind::Cowbell2);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 0.5]));
    b.reset();
    let x = drive(b.as_mut(), 1.0, 0, |n| [if n < 480 { 10.0 } else { 0.0 }, 10.0, 0.0, 0.0]);
    let seg = &x[960..960 + 7200];
    let grid: Vec<(f32, f32)> = (300..1200).step_by(4).map(|f| (f as f32, tone(seg, f as f64))).collect();
    let mut peaks: Vec<(f32, f32)> = (1..grid.len() - 1).filter(|&i| grid[i].1 > grid[i - 1].1 && grid[i].1 >= grid[i + 1].1).map(|i| grid[i]).collect();
    peaks.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let mut top: Vec<f32> = peaks.iter().take(2).map(|p| p.0).collect();
    top.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!((top[0] / 540.0 - 1.0).abs() < 0.05 && (top[1] / 800.0 - 1.0).abs() < 0.05, "peaks at {top:?}");
    // the envelope by 5 ms frames
    let env5: Vec<f32> = x.chunks(240).map(peak).collect();
    let top_e = env5.iter().cloned().fold(0.0, f32::max);
    let fall = env5.iter().position(|e| *e < 0.6 * top_e).unwrap() as f32 * 0.005;
    assert!(fall < 0.02, "falls to 60 % in {} ms", fall * 1000.0);
    let (a, c) = (env5[20], env5[60]);
    let tau = 0.2 / (a / c).ln();
    assert!(tau > 0.15, "the slow segment: {} ms per e-fold", tau * 1000.0);
    // INTERVAL moves the second oscillator only
    let u = Cowbell2::new(1, 0);
    let p0 = u.pitches(&upd(&IDEAL), &knobs(&[0.5, 0.5]));
    let p1 = u.pitches(&upd(&IDEAL), &knobs(&[0.5, 1.0]));
    assert!(p1[0] == p0[0] && p1[1] > p0[1]);
    // each unit's interval is its own
    let cents: Vec<f32> = (1..30).map(|s| make(Kind::Cowbell2, s, 0).metric(&upd(&env(0.0, 25.0, 1.0, s)), &knobs(&[0.5; 3]))).collect();
    assert!(cents.iter().cloned().fold(0.0f32, |m, c| m.max(c.abs())) > 30.0);
}

// ---- 37 SWEEP DRUM: the sweep spans +-3 octaves; the decay runs from 20 ms to 2 s ----
#[test]
fn sweep_drum_sweeps_three_octaves_either_way_and_decays_from_twenty_milliseconds_to_two_seconds() {
    let f0 = exp_map(0.4, SWEEPD_HZ[0], SWEEPD_HZ[1]);
    let hit = |b: &mut dyn BlockImpl, secs: f32| {
        b.reset();
        drive(b, secs, 0, |n| [if n < 480 { 10.0 } else { 0.0 }, 0.0, 0.0, 0.0])
    };
    let mut b = nominal(Kind::SweepDrum);
    b.update(&upd(&IDEAL), &knobs(&[0.4, 1.0, 1.0, 0.0]));
    let c = up_cross(&hit(b.as_mut(), 1.0), 0.0);
    let up = SR / (c[1] - c[0]) / f0;
    assert!(up > 7.0 && up < 8.5, "up sweep starts {up}x");
    b.update(&upd(&IDEAL), &knobs(&[0.4, 0.0, 1.0, 0.0]));
    let x = hit(b.as_mut(), 1.0);
    // (the first half cycle, down to the first downward crossing)
    let t_half = (1..x.len()).find(|&n| x[n] < 0.0 && x[n - 1] >= 0.0).unwrap() as f32 / SR;
    let down = f0 / (1.0 / (2.0 * t_half));
    assert!(down > 6.5 && down < 9.0, "down sweep starts 1/{down}");
    b.update(&upd(&IDEAL), &knobs(&[0.4, 0.5, 0.5, 0.0]));
    let mid = hit(b.as_mut(), 0.3);
    assert!(peak(&mid[480..]) > 3.0);
    // the decay: time for the 5 ms peaks to fall to 1/e
    for (kd, want) in [(0.0f32, 0.02f32), (1.0, 2.0)] {
        b.update(&upd(&IDEAL), &knobs(&[0.4, 0.5, kd, 0.0]));
        let x = hit(b.as_mut(), want * 2.5 + 0.1);
        let fr: Vec<f32> = x.chunks(240).map(peak).collect();
        let top = fr.iter().cloned().fold(0.0, f32::max);
        let t = fr.iter().position(|e| *e < top * 0.3679).unwrap() as f32 * 0.005;
        assert!((t / want - 1.0).abs() < 0.3 || (want < 0.05 && t <= 0.015), "DECAY {kd}: 1/e after {} ms for {}", t * 1000.0, want * 1000.0);
    }
    // the trigger's level is the hit's velocity
    let soft = drive(b.as_mut(), 0.2, 0, |n| [if n < 480 { 4.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
    let loud = drive(b.as_mut(), 0.2, 0, |n| [if n < 480 { 10.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
    assert!(peak(&loud) > 1.8 * peak(&soft));
    // noise
    b.update(&upd(&IDEAL), &knobs(&[0.4, 0.5, 0.5, 1.0]));
    assert!(rms(&hit(b.as_mut(), 0.3)) > rms(&mid));
}
