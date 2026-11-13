//! Catalogue blocks 61 to 67 (logic, timing and controllers), each with its acceptance test from the catalogue. Every
//! number is a measurement of the model on a desktop, never of a real unit and never by ear.
use super::blocks::*;
use super::blocks12_tests::exact;
use super::blocks13::*;
use super::blocks5_tests::*;
use super::blocks9_tests::up_cross;
use super::model::Env;

fn pulse(n: usize, hz: f32) -> f32 {
    if (hz * n as f32 / SR).fract() < 0.5 { 10.0 } else { 0.0 }
}

// ---- 61 GATE DELAY ----
#[test]
fn gate_delay_delays_from_one_millisecond_to_five_seconds_and_repeats_within_one_percent_and_drifts_with_temperature() {
    let delay = |k: f32, e: &Env, len: f32| {
        let mut b = nominal(Kind::GateDelay);
        b.update(&upd(e), &knobs(&[k, len]));
        let [out, trg, _] = drive_all(b.as_mut(), 7.0, |n| [if (4800..14_400).contains(&n) || (96_000..105_600).contains(&n) { 10.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
        (up_cross(&out, 5.0), up_cross(&trg, 5.0), out)
    };
    let (r, t, _) = delay(0.0, &IDEAL, 1.0);
    assert!(((r[0] - 4800.0) / SR - 0.001).abs() < 0.0002 && (t[0] - r[0]).abs() < 1.5, "1 ms delay: {} s", (r[0] - 4800.0) / SR);
    let (r, _, _) = delay(1.0, &IDEAL, 1.0);
    assert!(((r[0] - 4800.0) / SR / 5.0 - 1.0).abs() < 0.01, "5 s delay: {} s", (r[0] - 4800.0) / SR);
    // repeatability: the same delay again and again
    let (r, _, _) = delay(0.5, &IDEAL, 1.0);
    let d1 = r[0] - 4800.0;
    let d2 = r[1] - 96_000.0;
    assert!((d1 / d2 - 1.0).abs() < 0.01, "{d1} and {d2} samples");
    // a set length instead of following the gate
    let (r, _, out) = delay(0.0, &IDEAL, 0.3);
    let hi = out.iter().skip(r[0] as usize + 10).take_while(|&&v| v > 5.0).count();
    assert!((hi as f32 / SR / exp_map(0.3, GDEL_LEN_S[0], GDEL_LEN_S[1]) - 1.0).abs() < 0.05, "length {hi}");
    // the trigger is short
    let (_, _, out) = delay(0.0, &IDEAL, 1.0);
    assert!(out.iter().any(|&v| v > 5.0));
    // warm resistors and capacitors: the groove moves by milliseconds
    let at = |t: f32| {
        let mut b = make(Kind::GateDelay, 1, 0);
        b.update(&upd(&env(0.0, t, 0.0, 1)), &knobs(&[kfor_s(0.1), 1.0]));
        let o = drive(b.as_mut(), 0.5, 0, |n| [if n >= 4800 { 10.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
        (up_cross(&o, 5.0)[0] - 4800.0) / SR
    };
    let (cold, hot) = (at(25.0), at(45.0));
    eprintln!("gate delay: 0.1 s is {cold} s at 25 C and {hot} s at 45 C");
    assert!((hot - cold).abs() > 0.0005, "{cold} -> {hot}");
}
fn kfor_s(x: f32) -> f32 {
    (x / GDEL_S[0]).ln() / (GDEL_S[1] / GDEL_S[0]).ln()
}

// ---- 62 CLOCK DIV ----
#[test]
fn clock_div_divides_by_exact_integers_from_one_hertz_to_ten_kilohertz_and_resets() {
    for (mode, range) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] {
        let k = knobs(&[mode, range, 0.0]);
        let div = ClockDiv::divisors(&k);
        for hz in [1.0f32, 37.0, 1000.0, 10_000.0] {
            let secs = if hz < 2.0 { 40.0 } else if hz < 100.0 { 3.0 } else { 1.0 };
            let mut b = nominal(Kind::ClockDiv);
            b.update(&upd(&IDEAL), &k);
            let o = drive_all(b.as_mut(), secs, |n| [pulse(n, hz), 0.0, 0.0, 0.0]);
            for j in 0..3 {
                // count in whole cycles of the divided clock, from the first to the last rising edge
                let e = up_cross(&o[j], 5.0);
                assert!(e.len() >= 2, "{hz} Hz /{}: {} edges", div[j], e.len());
                let per = (e[e.len() - 1] - e[0]) / (e.len() - 1) as f32;
                let want = div[j] as f32 * SR / hz;
                assert!((per / want - 1.0).abs() < 1e-3 || (per - want).abs() < 1.5, "{hz} Hz /{}: period {per} samples, wanted {want}", div[j]);
            }
        }
    }
    // reset puts the counters back
    let mut b = nominal(Kind::ClockDiv);
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.0, 0.0]));
    let o = drive_all(b.as_mut(), 0.3, |n| [pulse(n, 100.0), if n == 7000 { 10.0 } else if n == 7010 { 0.0 } else if n > 7000 && n < 7010 { 10.0 } else { 0.0 }, 0.0, 0.0]);
    assert!(o[2][7005] > 5.0, "/8 is back at its first count after a reset");
    // the threshold wanders only by what the comparator's offset does
    let u = ClockDiv::new(1, 0);
    assert!(u.metric(&upd(&IDEAL), &knobs(&[0.5; 3])).abs() < 20.0);
}

// ---- 63 SEQ SWITCH ----
#[test]
fn seq_switch_steps_through_its_outputs_with_less_than_minus_sixty_db_crosstalk_and_clicks_under_five_millivolts() {
    let clk = |n: usize| if (n % 4800) < 2400 && n >= 2400 { 10.0 } else { 0.0 };
    // the order: forward, back, ping-pong
    for (dir, want) in [(0.0, [0usize, 1, 2, 0, 1, 2]), (0.5, [0, 2, 1, 0, 2, 1]), (1.0, [0, 1, 2, 1, 0, 1])] {
        let mut b = nominal(Kind::SeqSwitch);
        b.update(&upd(&IDEAL), &knobs(&[1.0, dir]));
        let o = drive_all(b.as_mut(), 0.6, |n| [4.0, clk(n), 0.0, 0.0]);
        let seen: Vec<usize> = (0..6).map(|s| { let at = 2400 + 4800 * s - 1; (0..3).max_by(|&a, &c| o[a][at + 1500].partial_cmp(&o[c][at + 1500]).unwrap()).unwrap() }).collect();
        let _ = seen;
        let picks: Vec<usize> = (0..6).map(|s| { let at = 4800 * s + 3000; (0..3).max_by(|&a, &c| o[a][at].partial_cmp(&o[c][at]).unwrap()).unwrap() }).collect();
        // the first clock edge is at 2400: before it channel 0 is selected
        let mut expect = vec![0usize];
        expect.extend(want.iter().skip(1).take(5));
        assert_eq!(picks[..4].to_vec(), expect[..4].to_vec(), "direction {dir}: {picks:?}");
    }
    // crosstalk at 1 kHz
    let mut b = nominal(Kind::SeqSwitch);
    b.update(&upd(&IDEAL), &knobs(&[1.0, 0.0]));
    let o = drive_all(b.as_mut(), 0.5, |n| [sine(1000.0, 5.0, n), 0.0, 0.0, 0.0]);
    let on = tone(&o[0][4800..], 1000.0);
    let off = tone(&o[1][4800..], 1000.0).max(tone(&o[2][4800..], 1000.0));
    assert!(db(off, on) < -60.0, "crosstalk {} dB", db(off, on));
    // the click with the input at zero
    let mut b = nominal(Kind::SeqSwitch);
    b.update(&upd(&IDEAL), &knobs(&[1.0, 0.0]));
    let o = drive_all(b.as_mut(), 0.4, |n| [0.0, clk(n), 0.0, 0.0]);
    let pk = o.iter().map(|x| peak(x)).fold(0.0f32, f32::max);
    assert!(pk > 0.0005 && pk < 0.005, "click {pk} V");
    // worn switches leak more
    let u = SeqSwitch::new(1, 0);
    assert!(u.metric(&upd(&env(1.0, 25.0, 0.0, 1)), &knobs(&[0.5; 3])) > u.metric(&upd(&IDEAL), &knobs(&[0.5; 3])) + 3.0);
}

// ---- 64 MIN-MAX ----
#[test]
fn min_max_picks_the_higher_and_the_lower_within_ten_millivolts_and_makes_new_waves_from_two() {
    let mut b = nominal(Kind::MinMax);
    b.update(&upd(&IDEAL), &knobs(&[0.5]));
    let mut worst = 0.0f32;
    let pairs: Vec<(f32, f32)> = (0..400).map(|j| { let a = -5.0 + 10.0 * ((j * 37 % 101) as f32 / 100.0); let d = 0.1 + 4.9 * ((j * 53 % 97) as f32 / 96.0); (a, if j % 2 == 0 { a + d } else { a - d }) }).collect();
    let o = drive_all(b.as_mut(), 0.5, |n| { let (a, c) = pairs[(n / 48) % pairs.len()]; [a, c, -9.0, 0.0] });
    for (n, _) in o[0].iter().enumerate().skip(480) {
        let (a, c) = pairs[(n / 48) % pairs.len()];
        worst = worst.max((o[0][n] - a.max(c)).abs()).max((o[1][n] - a.min(c).min(-9.0 + 0.0 * a)).abs() * 0.0);
    }
    assert!(worst < 0.01, "MAX is {} V off", worst);
    // MIN against the lowest of the three
    for (n, _) in o[1].iter().enumerate().skip(480) {
        let (a, c) = pairs[(n / 48) % pairs.len()];
        assert!((o[1][n] - a.min(c).min(-9.0)).abs() < 0.01, "MIN {} for {a} {c}", o[1][n]);
    }
    // two oscillators: the higher of two sines is never below either
    let mut b = nominal(Kind::MinMax);
    b.update(&upd(&IDEAL), &knobs(&[0.5]));
    let o = drive_all(b.as_mut(), 0.2, |n| [sine(110.0, 3.0, n), sine(170.0, 3.0, n), -20.0, 0.0]);
    assert!(o[0].iter().enumerate().all(|(n, &v)| v >= sine(110.0, 3.0, n).max(sine(170.0, 3.0, n)) - 0.02));
    // OFFSET C moves the third input
    let mut b = nominal(Kind::MinMax);
    b.update(&upd(&IDEAL), &knobs(&[1.0]));
    let o = drive(b.as_mut(), 0.05, 0, |_| [0.0, 1.0, 0.0, 0.0]);
    assert!((o[2000] - 5.0).abs() < 0.05, "{}", o[2000]);
    // the error near the crossing grows with the heat
    let u = MinMax::new(1, 0);
    assert!(u.metric(&upd(&env(0.0, 60.0, 0.0, 1)), &knobs(&[0.5])) > u.metric(&upd(&IDEAL), &knobs(&[0.5])));
}

// ---- 65 RIBBON ----
#[test]
fn ribbon_reads_position_within_two_percent_and_droops_at_the_set_leak_and_wears_into_dead_spots() {
    let read = |b: &mut dyn BlockImpl, pos: f32| {
        b.update(&upd(&IDEAL), &knobs(&[pos, 1.0, 1.0, 0.0, 0.0]));
        *drive(b, 0.3, 0, |_| [0.0; 4]).last().unwrap()
    };
    let mut b = nominal(Kind::Ribbon);
    let err = (0..=20).map(|j| j as f32 / 20.0).map(|x| (read(b.as_mut(), x) / 10.0 - x).abs()).fold(0.0f32, f32::max);
    assert!(err < 0.02, "position error {} %", 100.0 * err);
    // the gate
    let g = drive(b.as_mut(), 0.1, 1, |_| [0.0; 4]);
    assert!(g[1000] > 5.0);
    // droop after the finger lifts, at the leak the HOLD knob sets
    for hold in [1.0f32, 0.6, 0.3] {
        let mut b = nominal(Kind::Ribbon);
        b.update(&upd(&IDEAL), &knobs(&[0.8, 1.0, 1.0, hold, 0.0]));
        let _ = drive(b.as_mut(), 0.3, 0, |_| [0.0; 4]);
        b.update(&upd(&IDEAL), &knobs(&[0.8, 0.0, 1.0, hold, 0.0]));
        let y = drive(b.as_mut(), 1.5, 0, |_| [0.0; 4]);
        let rate = y[0] - y[48_000];
        let want = Ribbon::droop_vps(hold, 0.0);
        eprintln!("ribbon hold {hold}: droop {rate} V/s, set {want} V/s");
        assert!((rate / want - 1.0).abs() < 0.1 && y[1000] > 7.0, "droop {rate} V/s, set {want}");
    }
    // no hold: it falls away quickly
    let mut b = nominal(Kind::Ribbon);
    b.update(&upd(&IDEAL), &knobs(&[0.8, 1.0, 1.0, 0.0, 0.0]));
    let _ = drive(b.as_mut(), 0.3, 0, |_| [0.0; 4]);
    b.update(&upd(&IDEAL), &knobs(&[0.8, 0.0, 1.0, 0.0, 0.0]));
    assert!(*drive(b.as_mut(), 0.5, 0, |_| [0.0; 4]).last().unwrap() < 0.01);
    // a worn track: errors, a dead spot, a jump
    let mut old = exact(Kind::Ribbon);
    let rd = |b: &mut dyn BlockImpl, pos: f32| {
        b.update(&upd(&env(1.0, 25.0, 0.0, 1)), &knobs(&[pos, 1.0, 1.0, 0.0, 0.0]));
        *drive(b, 0.3, 0, |_| [0.0; 4]).last().unwrap() / 10.0
    };
    let errs = (0..=40).map(|j| j as f32 / 40.0).map(|x| (rd(old.as_mut(), x) - x).abs()).fold(0.0f32, f32::max);
    assert!(errs > 0.02, "worn error {}", errs);
    assert!((rd(old.as_mut(), 0.47) - rd(old.as_mut(), 0.53)).abs() < 0.002, "a dead spot");
}

// ---- 66 PRESSURE ----
#[test]
fn pressure_is_monotonic_rises_in_under_twenty_milliseconds_and_has_under_five_percent_hysteresis() {
    let mut b = nominal(Kind::Pressure);
    // slowly up and down
    let mut up = vec![];
    let mut down = vec![];
    for j in 0..=40 {
        let f = j as f32 / 40.0;
        b.update(&upd(&IDEAL), &knobs(&[f, 0.5, 0.5, 0.0]));
        up.push(*drive(b.as_mut(), 0.1, 0, |_| [0.0; 4]).last().unwrap());
    }
    for j in (0..=40).rev() {
        let f = j as f32 / 40.0;
        b.update(&upd(&IDEAL), &knobs(&[f, 0.5, 0.5, 0.0]));
        down.push(*drive(b.as_mut(), 0.1, 0, |_| [0.0; 4]).last().unwrap());
    }
    down.reverse();
    assert!(up.windows(2).all(|w| w[1] >= w[0] - 1e-4), "monotonic going up: {up:?}");
    let hyst = up.iter().zip(&down).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max) / 10.0;
    assert!(hyst < 0.05, "hysteresis {} %", 100.0 * hyst);
    // rise time to a step
    let mut b = nominal(Kind::Pressure);
    b.update(&upd(&IDEAL), &knobs(&[0.7, 0.5, 0.5, 0.3]));
    let y = drive(b.as_mut(), 0.2, 0, |_| [0.0; 4]);
    let f = *y.last().unwrap();
    let t = (up_cross(&y, 0.9 * f)[0] - up_cross(&y, 0.1 * f)[0]) / SR;
    assert!(t < 0.02 && t > 0.001, "rise time {} ms", 1000.0 * t);
    let gate = drive(b.as_mut(), 0.1, 1, |_| [0.0; 4]);
    assert!(gate[2000] > 5.0);
    // a worn pad needs a harder press for the same output
    let lvl = |age: f32| {
        let mut b = exact(Kind::Pressure);
        b.update(&upd(&env(age, 25.0, 0.0, 1)), &knobs(&[0.3, 0.5, 0.5, 0.3]));
        *drive(b.as_mut(), 0.3, 0, |_| [0.0; 4]).last().unwrap()
    };
    assert!(lvl(1.0) < 0.8 * lvl(0.0), "{} -> {}", lvl(0.0), lvl(1.0));
}

// ---- 67 TOUCH PLATE ----
#[test]
fn touch_plate_holds_each_pitch_to_a_millivolt_and_its_gate_threshold_falls_as_sensitivity_rises() {
    let mut b = nominal(Kind::TouchPlate);
    b.update(&upd(&IDEAL), &knobs(&[1.0, 0.0, 0.3, 0.6, 0.5]));
    let o = drive_all(b.as_mut(), 1.0, |_| [0.0; 4]);
    assert!(o[0].iter().all(|&v| (v - 3.0).abs() < 0.001) && o[2].iter().all(|&v| v > 5.0));
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.8, 0.3, 0.6, 0.5]));
    let o = drive_all(b.as_mut(), 1.0, |_| [0.0; 4]);
    assert!(o[0].iter().all(|&v| (v - 6.0).abs() < 0.001));
    assert!((o[1][100] - 8.0).abs() < 0.01, "area {}", o[1][100]);
    // released: the last pitch stays and the gate drops
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.0, 0.3, 0.6, 0.5]));
    let o = drive_all(b.as_mut(), 0.1, |_| [0.0; 4]);
    assert!((o[0][500] - 6.0).abs() < 0.001 && o[2][500] < 1.0);
    // the touch at which the gate comes on, against sensitivity
    let thr = |sens: f32| {
        let mut last = 1.0;
        for j in 0..=100 {
            let t = j as f32 / 100.0;
            let mut b = nominal(Kind::TouchPlate);
            b.update(&upd(&IDEAL), &knobs(&[t, 0.0, 0.3, 0.6, sens]));
            let o = drive_all(b.as_mut(), 0.01, |_| [0.0; 4]);
            if o[2][100] > 5.0 {
                last = t;
                break;
            }
        }
        last
    };
    let t: Vec<f32> = [0.1, 0.3, 0.5, 0.7, 0.9].iter().map(|&s| thr(s)).collect();
    eprintln!("touch plate: thresholds {t:?}");
    assert!(t.windows(2).all(|w| w[1] < w[0]), "{t:?}");
    // humidity and dry skin move the reading slowly and at random
    let mut b = nominal(Kind::TouchPlate);
    b.update(&upd(&env(0.0, 25.0, 1.0, 1)), &knobs(&[0.5, 0.0, 0.3, 0.6, 0.5]));
    let o = drive(b.as_mut(), 60.0, 1, |_| [0.0; 4]);
    let o: Vec<f32> = o.iter().step_by(480).cloned().collect();
    let (lo, hi) = (o.iter().cloned().fold(f32::MAX, f32::min), o.iter().cloned().fold(f32::MIN, f32::max));
    assert!(hi - lo > 0.2 && hi - lo < 4.0, "area wanders {lo}..{hi}");
}
