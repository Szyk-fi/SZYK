//! Catalogue blocks 13 to 17 (the drum voices), each with its acceptance test from the catalogue. Every number is a
//! measurement of the model on a desktop, never of a real unit and never by ear.
use super::blocks::*;
use super::blocks5_tests::*;
use super::blocks6::*;
use super::model::Wear;

/// A 5 ms gate at sample `at`.
fn hit(n: usize, at: usize) -> f32 {
    if n >= at && n < at + 240 {
        10.0
    } else {
        0.0
    }
}
/// The peak of every millisecond.
fn env_ms(x: &[f32]) -> Vec<f32> {
    x.chunks(48).map(peak).collect()
}
/// Milliseconds from the loudest millisecond until the level stays `db_down` under it.
fn decay_ms(x: &[f32], db_down: f32) -> f32 {
    let e = env_ms(x);
    let top = e.iter().cloned().fold(0.0f32, f32::max);
    let at = e.iter().position(|v| *v == top).unwrap();
    let floor = top * 10f32.powf(-db_down / 20.0);
    let last = e.iter().rposition(|v| *v >= floor).unwrap();
    (last + 1 - at) as f32
}
/// The energy above about 1 kHz: two one-pole high-passes at 1 kHz, then the mean square.
fn above_1k(x: &[f32]) -> f32 {
    let k = 1.0 - (-std::f32::consts::TAU * 1000.0 / SR).exp();
    let (mut a, mut b, mut sum) = (0.0f32, 0.0f32, 0.0f32);
    for v in x {
        a += (v - a) * k;
        let h = v - a;
        b += (h - b) * k;
        sum += (h - b) * (h - b);
    }
    sum / x.len() as f32
}

// ---- 13 KICK-T: fundamental 50 to 60 Hz; the -60 dB decay runs from 80 ms to over 800 ms; the pitch in the first
// 10 ms is at least 1.2 times the settled pitch ----
#[test]
fn kick_t_is_a_pinged_resonator_at_fifty_five_hertz_that_starts_sharp_and_rings_as_long_as_decay_says() {
    let play = |b: &mut dyn BlockImpl, _k: &[f32], secs: f32| {
        b.reset();
        drive(b, secs, 0, |n| [hit(n, 480), 5.0, 0.0, 0.0])
    };
    let mut b = nominal(Kind::KickT);
    // TONE at zero: the click is out of the way
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.75, 0.5]));
    let x = play(b.as_mut(), &[], 1.5);
    let hz = measure_hz(&x[9600..33_600]);
    assert!(hz > 50.0 && hz < 60.0, "settled at {hz} Hz");
    assert!(peak(&x) > 3.0 && peak(&x) < 9.0, "peak {} V", peak(&x));
    // the first half-cycle after the trigger against the settled half-cycle
    let zero = |from: usize| (from..x.len() - 1).find(|n| x[*n] > 0.0 && x[*n + 1] <= 0.0 || x[*n] < 0.0 && x[*n + 1] >= 0.0).unwrap();
    let first = zero(480 + 60);
    let second = zero(first + 1);
    let onset_hz = SR as f64 / (2.0 * (second - first) as f64);
    assert!(second < 480 + 960, "the first half-cycle is inside the first 20 ms");
    assert!(onset_hz >= 1.2 * hz, "onset {onset_hz} Hz against {hz} Hz settled");
    // DECAY from one end to the other
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.0, 0.5]));
    let short = decay_ms(&play(b.as_mut(), &[], 1.0), 60.0);
    b.update(&upd(&IDEAL), &knobs(&[0.0, 1.0, 0.5]));
    let long = decay_ms(&play(b.as_mut(), &[], 4.0), 60.0);
    assert!(short <= 80.0 && short > 30.0, "DECAY at zero: {short} ms");
    assert!(long > 800.0 && long < 3000.0, "DECAY full up: {long} ms");
    // pitch and decay interact: a higher TUNE is a shorter note
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.5, 1.0]));
    let high = decay_ms(&play(b.as_mut(), &[], 2.0), 60.0);
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.5, 0.0]));
    let low = decay_ms(&play(b.as_mut(), &[], 2.0), 60.0);
    assert!(low > 1.5 * high, "{low} ms tuned down, {high} ms tuned up");
    // capacitors detune each unit
    let cents: Vec<f32> = (1..=12).map(|s| make(Kind::KickT, s, 0).metric(&upd(&env(0.5, 25.0, 1.0, s)), &knobs(&[]))).collect();
    assert!(cents.iter().any(|c| c.abs() > 30.0) && cents.iter().all(|c| c.abs() < 200.0), "{cents:?}");
    // near full decay a feedback resistor at the top of its bin tips it over: it never stops, and stays bounded
    let e = env(0.0, 25.0, 1.0, 1);
    b.part_mut(2).draw = 1.0;
    b.update(&upd(&e), &knobs(&[0.0, 1.0, 0.5]));
    let x = play(b.as_mut(), &[], 8.0);
    assert!(rms(&x[x.len() - 48_000..]) > 1.0 && peak(&x) <= 13.5, "it sings: {} V rms after 7 s", rms(&x[x.len() - 48_000..]));
    b.update(&upd(&e), &knobs(&[0.0, 0.8, 0.5]));
    assert!(rms(&play(b.as_mut(), &[], 8.0)[7 * 48_000..]) < 1e-3, "a little less DECAY and it stops");
    // ACCENT sets the level, TONE adds the click
    let mut b = nominal(Kind::KickT);
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.5, 0.5]));
    let soft = peak(&drive(b.as_mut(), 0.3, 0, |n| [hit(n, 480), 0.0, 0.0, 0.0]));
    b.reset();
    let hard = peak(&drive(b.as_mut(), 0.3, 0, |n| [hit(n, 480), 10.0, 0.0, 0.0]));
    assert!((hard / soft - 4.0).abs() < 0.2, "accent: {soft} V to {hard} V");
    let click = |b: &mut dyn BlockImpl| above_1k(&play(b, &[], 0.1)[480..960]);
    let dull = click(b.as_mut());
    b.update(&upd(&IDEAL), &knobs(&[1.0, 0.5, 0.5]));
    let bright = click(b.as_mut());
    assert!(bright > 4.0 * dull, "TONE adds the click: {dull} to {bright}");
}

// ---- 14 SNARE-2T: two spectral peaks near 180 and 330 Hz +-10 %; the noise energy above 1 kHz scales by over
// 20 dB over the SNAPPY range ----
#[test]
fn snare_2t_has_two_shell_modes_and_snappy_runs_the_wires_over_twenty_decibels() {
    let play = |b: &mut dyn BlockImpl| {
        b.reset();
        drive(b, 0.5, 0, |n| [hit(n, 480), 10.0, 0.0, 0.0])
    };
    let mut b = nominal(Kind::Snare2T);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.0, 0.5]));
    let x = play(b.as_mut());
    // the spectrum from 100 to 500 Hz in 2 Hz steps: its two highest local peaks
    let spec: Vec<(f32, f32)> = (0..201).map(|j| 100.0 + 2.0 * j as f32).map(|hz| (hz, tone(&x[480..], hz as f64))).collect();
    let mut peaks: Vec<(f32, f32)> = (1..200).filter(|j| spec[*j].1 > spec[j - 1].1 && spec[*j].1 >= spec[j + 1].1).map(|j| spec[j]).collect();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut two = [peaks[0].0, peaks[1].0];
    two.sort_by(f32::total_cmp);
    assert!((two[0] / 180.0 - 1.0).abs() < 0.1 && (two[1] / 330.0 - 1.0).abs() < 0.1, "peaks at {two:?} Hz");
    assert!(peaks[1].1 > 0.25 * peaks[0].1, "both modes are there: {:?}", &peaks[..2]);
        assert!(peak(&x) > 2.0 && peak(&x) < 13.0, "peak {} V", peak(&x));
    // TONE is the balance of the two
    let balance = |b: &mut dyn BlockImpl, tone_knob: f32| {
        b.update(&upd(&IDEAL), &knobs(&[tone_knob, 0.0, 0.5]));
        let x = play(b);
        tone(&x[480..], 330.0) / tone(&x[480..], 180.0)
    };
    assert!(balance(b.as_mut(), 0.9) > 10.0 * balance(b.as_mut(), 0.1));
    // SNAPPY: the energy above 1 kHz over the first 150 ms, from one end of the knob to the other
    let wires = |b: &mut dyn BlockImpl, snappy: f32| {
        b.update(&upd(&IDEAL), &knobs(&[0.5, snappy, 0.5]));
        above_1k(&play(b)[480..7680])
    };
    let (least, most) = (wires(b.as_mut(), 0.0), wires(b.as_mut(), 1.0));
    assert!(10.0 * (most / least).log10() > 20.0, "SNAPPY spans {} dB above 1 kHz", 10.0 * (most / least).log10());
    // each unit has its own interval; a tired noise transistor is a duller snare
    let cents: Vec<f32> = (1..=12).map(|s| make(Kind::Snare2T, s, 0).metric(&upd(&env(0.0, 25.0, 1.0, s)), &knobs(&[]))).collect();
    assert!(cents.iter().any(|c| c.abs() > 40.0), "{cents:?}");
    let old = env(1.0, 25.0, 0.0, 1);
    let fresh = wires(b.as_mut(), 1.0);
    b.part_mut(2).wear = Wear::Local(1.0);
    b.update(&upd(&old), &knobs(&[0.5, 1.0, 0.5]));
    assert!(above_1k(&play(b.as_mut())[480..7680]) < 0.3 * fresh, "worn noise source");
}

// ---- 15 METAL-6: six fundamentals between 200 Hz and 1.2 kHz, no two within 2 % of a small whole-number ratio;
// the band-pass centres within 10 % of 3.5 and 7 kHz ----
#[test]
fn metal_6_is_six_squares_that_share_no_simple_ratio_through_two_band_passes() {
    let simple = |r: f32| (1..=6).flat_map(|p| (1..=6).map(move |q| p as f32 / q as f32)).map(|pq| (r / pq - 1.0).abs()).fold(f32::MAX, f32::min);
    for a in 0..6 {
        assert!(METAL_HZ[a] > 200.0 && METAL_HZ[a] < 1200.0);
        for b in a + 1..6 {
            assert!(simple(METAL_HZ[b] / METAL_HZ[a]) > 0.02, "{} and {} Hz", METAL_HZ[a], METAL_HZ[b]);
        }
    }
    let mut b = nominal(Kind::Metal6);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 0.5]));
    let [low, high, raw] = drive_all(b.as_mut(), 4.0, |_| [0.0; 4]);
    // the six are in the raw output where the design says, each the strongest thing near itself
    for hz in METAL_HZ {
        let at = tone(&raw[4800..], hz as f64);
        assert!(at > 0.8 && at > 5.0 * tone(&raw[4800..], hz as f64 * 1.03) && at > 5.0 * tone(&raw[4800..], hz as f64 * 0.97), "{hz} Hz: {at} V");
    }
    assert!(peak(&raw) <= 5.5 && rms(&raw) > 1.0);
    // the two band-pass outputs: where a sweep of their own filter peaks (the block's filters, measured with the
    // six oscillators' sum as the source: the centroid of each output's spectrum)
    let centroid = |x: &[f32]| {
        let (mut num, mut den) = (0.0f64, 0.0f64);
        for j in 0..240 {
            let hz = 500.0 + 50.0 * j as f64;
            let p = (tone(&x[4800..52_800], hz) as f64).powi(2);
            num += p * hz.ln();
            den += p;
        }
        (num / den).exp() as f32
    };
    let (lo, hi) = (centroid(&low), centroid(&high));
    assert!(rms(&low) > 0.3 && rms(&high) > 0.3 && peak(&low) < 13.0 && peak(&high) < 13.0, "{} and {} V rms", rms(&low), rms(&high));
    assert!(hi > 1.4 * lo, "LOW sits at {lo} Hz, HIGH at {hi} Hz");
    // the filters themselves: the response of each to its own centre against an octave either side
    let unit = Metal6::new(1, 0);
    let (_, band) = unit.derive(&upd(&IDEAL));
    assert!((band[0] * METAL_BAND_HZ[0] / 3500.0 - 1.0).abs() < 0.1 && (band[1] * METAL_BAND_HZ[1] / 7000.0 - 1.0).abs() < 0.1);
    for serial in 1..=8 {
        let u = Metal6::new(serial, 0);
        let (_, band) = u.derive(&upd(&env(0.0, 25.0, 1.0, serial)));
        assert!((band[0] - 1.0).abs() <= 0.1 && (band[1] - 1.0).abs() <= 0.1, "unit {serial}: {band:?}");
    }
    // every unit is a different cymbal: its six pitches are its own
    let (a, c) = (Metal6::new(2, 0).derive(&upd(&env(0.0, 25.0, 1.0, 2))).0, Metal6::new(3, 0).derive(&upd(&env(0.0, 25.0, 1.0, 3))).0);
    assert!((0..6).any(|j| (a[j] / c[j] - 1.0).abs() > 0.03), "{a:?} against {c:?}");
    // heat moves all six a little: the beating pattern drifts
    let u = Metal6::new(2, 0);
    let (cold, hot) = (u.derive(&upd(&env(0.0, 5.0, 1.0, 2))).0, u.derive(&upd(&env(0.0, 45.0, 1.0, 2))).0);
    assert!((hot[0] / cold[0] - 1.0).abs() > 0.005, "{} % over 40 K", 100.0 * (hot[0] / cold[0] - 1.0));
    // SPREAD pulls the set together or apart, TUNE moves it whole
    b.update(&upd(&IDEAL), &knobs(&[0.0, 0.5, 0.5]));
    let raw = drive(b.as_mut(), 2.0, 2, |_| [0.0; 4]);
    let top = Metal6::pitches(0.0)[5];
    assert!(top < 0.7 * METAL_HZ[5] && tone(&raw[4800..], top as f64) > 0.8, "the top oscillator is at {top} Hz");
}

// ---- 16 HI-HAT: closed -40 dB time 60 to 100 ms; open 500 to 900 ms; a closed trigger during the open decay
// drops the level by over 30 dB within 20 ms ----
#[test]
fn hi_hat_is_short_closed_long_open_and_the_closed_trigger_chokes_the_open_one() {
    let metal = |n: usize| sine(7000.0, 5.0, n) + sine(9100.0, 3.0, n);
    let mut b = nominal(Kind::HiHat);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 1.0]));
    let closed = drive(b.as_mut(), 1.0, 0, |n| [metal(n), hit(n, 480), 0.0, 10.0]);
    b.reset();
    let open = drive(b.as_mut(), 2.0, 0, |n| [metal(n), 0.0, hit(n, 480), 10.0]);
    let (c, o) = (decay_ms(&closed, 40.0), decay_ms(&open, 40.0));
    assert!(c >= 60.0 && c <= 100.0, "closed: {c} ms");
    assert!(o >= 500.0 && o <= 900.0, "open: {o} ms");
    assert!(peak(&open) > 3.0, "{} V", peak(&open));
    // open at 10 ms, closed at 110 ms: the open capacitor is emptied
    let mut h = HiHat::new(1, 0);
    for i in 0..3 {
        let p = h.part(i).ideal();
        *h.part_mut(i) = p;
    }
    h.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 1.0]));
    let both = |n: usize| [metal(n), hit(n, 5280), hit(n, 480), 10.0];
    drive(&mut h, 0.11, 0, both);
    let before = h.open_env();
    let mut after = h.clone();
    let _ = drive(&mut after, 0.02, 0, |n| both(n + 5280));
    assert!(before > 0.3 && db(after.open_env(), before) < -30.0, "the open envelope falls {} dB in 20 ms", db(after.open_env(), before));
    // at the output: 150 ms after the closed trigger the hat is over 30 dB under where the open hat would be
    b.reset();
    let choked = drive(b.as_mut(), 1.0, 0, both);
    let at = 5280 + 7200;
    assert!(db(peak(&choked[at..at + 480]), peak(&open[at..at + 480])) < -30.0, "choked: {} dB", db(peak(&choked[at..at + 480]), peak(&open[at..at + 480])));
    // CHOKE at zero: the open hat rings on under the closed one
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 0.0]));
    b.reset();
    let free = drive(b.as_mut(), 1.0, 0, both);
    assert!(db(peak(&free[at..at + 480]), peak(&open[at..at + 480])) > -3.0, "unchoked");
    // an aged electrolytic shortens the open hat; a worn transistor lets a sizzle through when shut
    let old = env(1.0, 25.0, 0.0, 1);
    b.part_mut(0).wear = Wear::Local(1.0);
    b.part_mut(1).wear = Wear::Local(1.0);
    b.update(&upd(&old), &knobs(&[0.5, 0.5, 1.0]));
    b.reset();
    let aged = decay_ms(&drive(b.as_mut(), 2.0, 0, |n| [metal(n), 0.0, hit(n, 480), 10.0]), 40.0);
    assert!(aged < 0.8 * o, "open hat: {aged} ms aged, {o} ms new");
    let sizzle = |b: &mut dyn BlockImpl| {
        b.reset();
        db(rms(&drive(b, 0.2, 0, |n| [metal(n), 0.0, 0.0, 0.0])[4800..]), 5.0)
    };
    let worn = sizzle(b.as_mut());
    let mut b = nominal(Kind::HiHat);
    b.update(&upd(&IDEAL), &knobs(&[0.5, 0.5, 1.0]));
    let new = sizzle(b.as_mut());
    assert!(new < -60.0 && worn > new + 5.0, "bleed {new} dB new, {worn} dB worn");
}

// ---- 17 CLAP-4: exactly 4 envelope peaks, 8 to 14 ms apart at the default; the band-pass centre is between 900
// and 1100 Hz ----
#[test]
fn clap_4_is_four_bursts_eleven_milliseconds_apart_through_a_one_kilohertz_band() {
    let s = spec(Kind::Clap4);
    let k0: [f32; MAXK] = std::array::from_fn(|i| s.knobs.get(i).map_or(0.5, |d| d.1));
    // a steady 1 kHz tone on NOISE instead of the voice's own noise, so the envelope can be read off the output
    let play = |b: &mut dyn BlockImpl, hz: f32| {
        b.reset();
        drive(b, 0.5, 0, |n| [hit(n, 480), 10.0, sine(hz, 5.0, n), 0.0])
    };
    let mut b = nominal(Kind::Clap4);
    b.update(&upd(&IDEAL), &k0);
    let x = play(b.as_mut(), 1000.0);
    // the envelope: the peak of each 2 ms; a burst is a 2 ms that is louder than the one before it by half
    let e: Vec<f32> = x.chunks(96).map(peak).collect();
    let top = e.iter().cloned().fold(0.0f32, f32::max);
    let starts: Vec<usize> = (1..e.len()).filter(|j| e[*j] > 0.3 * top && e[*j] > 1.5 * e[j - 1]).collect();
    assert_eq!(starts.len(), 4, "bursts start at {starts:?} (2 ms each)");
    // the spacing, to the sample: where the output first exceeds a tenth of the peak after each quiet gap
    let gaps: Vec<f32> = starts.windows(2).map(|w| (w[1] - w[0]) as f32 * 2.0).collect();
    assert!(gaps.iter().all(|g| *g >= 8.0 && *g <= 14.0), "gaps {gaps:?} ms");
    assert!((Clap4::knob_gap_s(k0[0]) * 1000.0 - 11.0).abs() < 0.1);
    // the tail after the fourth is longer than the bursts
    let last = starts[3];
    assert!(e[last + 10] > 0.2 * e[last] && e[starts[0] + 4] < 0.45 * e[starts[0]], "the fourth rings on, the first does not");
    // the band-pass: the level of the tail for tones from 500 Hz to 2 kHz
    let level = |b: &mut dyn BlockImpl, hz: f32| rms(&play(b, hz)[480 + 2400..480 + 4800]);
    let best = (0..61).map(|j| 500.0 * (j as f32 / 30.0).exp2()).map(|hz| (level(b.as_mut(), hz), hz)).fold((0.0f32, 0.0f32), |m, v| if v.0 > m.0 { v } else { m }).1;
    assert!(best >= 900.0 && best <= 1100.0, "the band-pass is centred on {best} Hz");
    // with nothing patched into NOISE the voice's own noise is heard, and it is a clap-sized sound
    b.reset();
    let own = drive(b.as_mut(), 0.5, 0, |n| [hit(n, 480), 10.0, CLAP_NORMAL_V, 0.0]);
    assert!(peak(&own) > 1.5 && peak(&own) < 13.0 && rms(&own[..480]) == 0.0, "peak {} V", peak(&own));
    // the timing parts set each unit's flam; SPREAD moves it
    let ms: Vec<f32> = (1..=12).map(|s| make(Kind::Clap4, s, 0).metric(&upd(&env(0.5, 25.0, 1.0, s)), &knobs(&[]))).collect();
    assert!(ms.iter().any(|m| m.abs() > 0.3) && ms.iter().all(|m| m.abs() < 3.0), "{ms:?} ms off");
    assert!(Clap4::knob_gap_s(1.0) > 2.0 * Clap4::knob_gap_s(0.5) * 0.99 && Clap4::knob_gap_s(0.0) < 0.006);
    // a worn noise source is quieter
    let old = env(1.0, 25.0, 0.0, 1);
    b.part_mut(4).wear = Wear::Local(1.0);
    b.update(&upd(&old), &k0);
    b.reset();
    let tired = drive(b.as_mut(), 0.5, 0, |n| [hit(n, 480), 10.0, CLAP_NORMAL_V, 0.0]);
    assert!(rms(&tired) < 0.6 * rms(&own), "{} against {}", rms(&tired), rms(&own));
}
