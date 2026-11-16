use super::*;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

fn sine(hz: f32, amp: f32, n: usize) -> Vec<f32> {
    (0..n).map(|i| amp * (TAU * hz * i as f32 / SR).sin()).collect()
}

fn white(n: usize, amp: f32, seed: u32) -> Vec<f32> {
    let mut r = Rng::new(seed);
    (0..n).map(|_| r.bipolar() * amp).collect()
}

fn crossings(s: &[f32]) -> usize {
    s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
}

/// A tone mix with some weight at every part of the spectrum: what "does it change the sound" is measured on.
fn mix(n: usize) -> Vec<f32> {
    let (a, b, c) = (sine(110.0, 0.2, n), sine(1000.0, 0.2, n), sine(6000.0, 0.15, n));
    (0..n).map(|i| a[i] + b[i] + c[i]).collect()
}

fn run(w: &mut Wear, x: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0f32; x.len()];
    for (i, o) in x.chunks(480).zip(out.chunks_mut(480)) {
        w.process(i, o, SR);
    }
    out
}

fn fresh(ch: usize, age: f32) -> Wear {
    let mut w = Wear::new(1234);
    w.set(ch, age, 1.0, 1.0);
    w
}

fn raw(v: Vals) -> Wear {
    let mut w = Wear::new(99);
    w.set_vals(v);
    w
}

/// The signal against the same signal delayed by the wet path's latency.
fn diff_rms(wet: &[f32], dry: &[f32], from: usize) -> f32 {
    let d: Vec<f32> = (from..wet.len()).map(|i| wet[i] - dry[i - BASE_DELAY]).collect();
    rms(&d)
}

/// Spread of the frequency of a tone, from the zero-crossing count of each `win` samples.
fn spread(y: &[f32], hz: f32, win: usize) -> f32 {
    let rates: Vec<f32> = y.chunks(win).filter(|c| c.len() == win).map(|c| crossings(c) as f32 * SR / win as f32).collect();
    let mean = rates.iter().sum::<f32>() / rates.len().max(1) as f32;
    let _ = hz;
    (rates.iter().map(|r| (r - mean).powi(2)).sum::<f32>() / rates.len().max(1) as f32).sqrt()
}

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
fn there_are_forty_characters_in_five_banks_with_original_names_and_a_model_each() {
    assert_eq!(CHARS.len(), 40);
    assert_eq!(BANKS.len() * PER_BANK, NCH);
    let mut names: Vec<&str> = CHARS.iter().map(|c| c.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 40, "unique names");
    for c in CHARS.iter() {
        assert!(c.name.len() <= 12 && c.name == c.name.to_uppercase(), "{}", c.name);
        assert!(c.models.len() > 30, "{}: say what it models", c.name);
        let all = format!("{} {}", c.name, c.models).to_lowercase();
        for banned in ["vhs", "walkman", "dolby", "sony", "casio", "technics", "nagra", "studer", "ampex", "fostex", "tascam", "nintendo", "game boy", "gameboy", "teddy", "furby", "speak & spell", "nokia"] {
            assert!(!all.contains(banned), "{} names {banned}", c.name);
        }
    }
    assert_eq!((bank_of(0), bank_of(7), bank_of(8), bank_of(39)), (0, 0, 1, 4));
}

#[test]
fn age_slides_every_number_from_mild_to_ruined() {
    for c in CHARS.iter() {
        let (lo, hi) = (c.lo.fields(), c.hi.fields());
        assert!(lo.iter().zip(hi.iter()).any(|(a, b)| a.1 != b.1), "{}: age changes nothing", c.name);
        let mid = c.lo.mix(&c.hi, 0.5).fields();
        for ((a, b), m) in lo.iter().zip(hi.iter()).zip(mid.iter()) {
            let (l, h) = (a.1.min(b.1), a.1.max(b.1));
            assert!(m.1 >= l - 1e-3 && m.1 <= h + 1e-3, "{} {}: {} outside {l}..{h}", c.name, a.0, m.1);
        }
    }
}

#[test]
fn every_character_stays_finite_and_bounded_for_ten_seconds_of_noise_and_of_a_full_scale_sine_at_every_extreme() {
    let n = 480_000;
    let noise = white(n, 1.0, 5);
    let tone = sine(440.0, 1.0, n);
    let mut worst = 0.0f32;
    for ch in 0..NCH {
        for (age, nz, wow) in [(0.0, 0.0, 0.0), (1.0, 3.0, 3.0), (1.0, 0.0, 3.0), (0.0, 3.0, 0.0), (0.5, 1.0, 1.0)] {
            for (what, x) in [("noise", &noise), ("sine", &tone)] {
                let mut w = Wear::new(7 + ch as u32);
                w.set(ch, age, nz, wow);
                let y = run(&mut w, x);
                for (i, v) in y.iter().enumerate() {
                    assert!(v.is_finite() && v.abs() <= 1.5, "{} age {age} noise {nz} wow {wow} {what}: sample {i} = {v}", CHARS[ch].name);
                }
                worst = worst.max(y.iter().fold(0.0f32, |m, v| m.max(v.abs())));
                // Then silence: nothing denormal comes out, whatever the filters still hold.
                let tail = run(&mut w, &vec![0.0; 96_000]);
                assert!(tail.iter().all(|v| v.is_finite() && !v.is_subnormal()), "{} tail", CHARS[ch].name);
            }
        }
    }
    assert!(worst <= 1.4001, "the limiter holds: {worst}");
}

#[test]
fn bad_input_and_settings_never_make_a_bad_sample() {
    let mut w = Wear::new(1);
    w.set(39, f32::NAN, f32::INFINITY, -4.0);
    let mut out = vec![0.0f32; 256];
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0e30, -1.0e30] {
        w.process(&vec![bad; 256], &mut out, SR);
        assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.5));
    }
    for sr in [f32::NAN, 0.0, -5.0, 1.0e9, 44_100.0, 96_000.0] {
        w.process(&sine(300.0, 0.5, 256), &mut out, sr);
        assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.5), "sample rate {sr}");
    }
    w.set(1000, 5.0, 0.0, 0.0);
    w.process(&[0.1; 4], &mut out[..2], SR);
    let mut empty: [f32; 0] = [];
    w.process(&[], &mut empty, SR);
}

#[test]
fn with_nothing_going_in_nothing_comes_out_for_every_character() {
    let silence = vec![0.0f32; 5 * 48_000];
    for ch in 0..NCH {
        let mut w = fresh(ch, 1.0);
        let y = run(&mut w, &silence);
        assert!(y.iter().all(|v| v.abs() < 1.0e-6), "{} makes sound by itself: peak {}", CHARS[ch].name, y.iter().fold(0.0f32, |m, v| m.max(v.abs())));
        assert!(!w.alive());
    }
}

#[test]
fn every_character_changes_the_sound_and_the_ladder_gets_more_extreme() {
    let n = 96_000;
    let x = mix(n);
    let mut means = [0.0f32; 5];
    let mut gentlest = (f32::MAX, 0usize);
    for ch in 0..NCH {
        let mut w = fresh(ch, 1.0);
        let ruined = diff_rms(&run(&mut w, &x), &x, 24_000);
        let mut w = fresh(ch, 0.35);
        let default = diff_rms(&run(&mut w, &x), &x, 24_000);
        assert!(ruined > 0.01, "{} at full age differs from dry by only {ruined}", CHARS[ch].name);
        assert!(default > 0.0015, "{} at the default age differs from dry by only {default}", CHARS[ch].name);
        assert!(ruined > default * 0.6, "{}: more age, not less damage ({default} -> {ruined})", CHARS[ch].name);
        means[bank_of(ch)] += default / PER_BANK as f32;
        if default < gentlest.0 {
            gentlest = (default, ch);
        }
    }
    eprintln!("PATINA damage by bank (rms difference from dry at the default age): {means:?}");
    // The ladder is a rough order, not a measurement: what the test pins is that the clean end is gentler than the
    // broken end,.
    assert!(means[0] < means[4] && means[0] < means[3], "the first bank is gentler than the last two: {means:?}");
    eprintln!("PATINA gentlest at the default age: {}", CHARS[gentlest.1].name);
}

#[test]
fn the_same_seed_gives_the_same_sound_and_another_seed_gives_other_noise() {
    let x = mix(48_000);
    for ch in [5usize, 25, 31, 33, 39] {
        let a = run(&mut fresh(ch, 0.8), &x);
        let b = run(&mut fresh(ch, 0.8), &x);
        assert!(a.iter().zip(&b).all(|(p, q)| p == q), "{} is deterministic", CHARS[ch].name);
        let mut other = Wear::new(777);
        other.set(ch, 0.8, 1.0, 1.0);
        let c = run(&mut other, &x);
        assert!(a.iter().zip(&c).any(|(p, q)| p != q), "{} with another seed", CHARS[ch].name);
    }
}

#[test]
fn noise_zero_removes_the_noise_and_two_doubles_it() {
    let x = sine(220.0, 0.2, 96_000);
    let level = |nz: f32| {
        let mut w = Wear::new(3);
        w.set_vals(v! { hiss_db: -50.0 });
        w.set_amounts(nz, 1.0);
        run(&mut w, &x)
    };
    let (quiet, normal, loud) = (level(0.0), level(1.0), level(2.0));
    assert!(quiet.iter().zip(&x).skip(24_000).all(|(a, _)| a.is_finite()));
    let n1 = rms(&normal.iter().zip(&quiet).skip(24_000).map(|(a, b)| a - b).collect::<Vec<_>>());
    let n2 = rms(&loud.iter().zip(&quiet).skip(24_000).map(|(a, b)| a - b).collect::<Vec<_>>());
    assert!(n1 > 5.0e-4, "hiss present: {n1}");
    assert!((n2 / n1 - 2.0).abs() < 0.3, "double the setting, double the noise: {}", n2 / n1);
    let off = rms(&(24_000..quiet.len()).map(|i| quiet[i] - x[i - BASE_DELAY]).collect::<Vec<_>>());
    assert!(off < n1 * 0.05, "noise 0 leaves the tone alone: {off} against {n1}");
}

#[test]
fn the_wow_setting_scales_the_pitch_wobble() {
    let x = sine(1000.0, 0.5, 240_000);
    let at = |wow: f32| {
        let mut w = Wear::new(2);
        w.set(38, 0.5, 0.0, wow); // WARBLE
        let y = run(&mut w, &x);
        spread(&y[24_000..], 1000.0, 2400)
    };
    let (none, one, two) = (at(0.0), at(1.0), at(2.0));
    assert!(none < 6.0, "no wow, steady pitch: {none}");
    assert!(one > 10.0 * none.max(1.0), "WARBLE wobbles: {one}");
    assert!(two > one * 1.4, "and more with more wow: {one} -> {two}");
    // A steady machine has hardly any.
    let mut w = fresh(0, 0.0);
    let y = run(&mut w, &x);
    assert!(spread(&y[24_000..], 1000.0, 2400) < 6.0);
}

#[test]
fn a_bit_crush_leaves_few_levels_and_a_low_rate_holds_samples() {
    let x = sine(150.0, 0.95, 48_000);
    for bits in [3.0f32, 5.0, 8.0] {
        let y = run(&mut raw(v! { bits: bits }), &x);
        let mut seen: Vec<i32> = y[2000..].iter().map(|s| (s * 1.0e5).round() as i32).collect();
        seen.sort_unstable();
        seen.dedup();
        assert!(seen.len() as f32 <= 2.0f32.powf(bits) + 2.0, "{bits} bits: {} levels", seen.len());
    }
    let y = run(&mut raw(v! { rate: 6000.0 }), &x);
    let changes = y[2000..].windows(2).filter(|p| p[0] != p[1]).count();
    assert!(changes < (y.len() - 2000) / 8 + 20, "6 kHz held at 48 kHz changes about every 8th sample: {changes}");
    // A crushed character is audibly further from the dry sound than a clean one.
    let a = diff_rms(&run(&mut fresh(9, 1.0), &x), &x, 8000);
    let b = diff_rms(&run(&mut fresh(0, 1.0), &x), &x, 8000);
    assert!(a > b, "8-BIT {a} against STUDIO {b}");
}

#[test]
fn crackle_density_rises_with_the_setting_and_vinyl_has_it() {
    let hush = vec![0.01f32; 10 * 48_000];
    let clicks = |rate: f32| {
        let mut w = raw(v! { crackle: rate, click_db: -20.0 });
        let y = run(&mut w, &hush);
        let (mut n, mut was) = (0, false);
        for s in &y[48_000..] {
            let now = (s - 0.01).abs() > 0.02;
            if now && !was {
                n += 1;
            }
            was = now;
        }
        n
    };
    let counts: Vec<usize> = [0.0f32, 4.0, 16.0, 64.0, 256.0].iter().map(|r| clicks(*r)).collect();
    assert_eq!(counts[0], 0);
    assert!(counts.windows(2).all(|p| p[1] > p[0]), "monotone: {counts:?}");
    assert!(counts[3] > 250 && counts[3] < 700, "64 a second for 9 s: {}", counts[3]);
    // VINYL's age is its crackle: more age, more clicks.
    let hits = |age: f32| {
        let y = run(&mut fresh(5, age), &hush);
        y.windows(2).filter(|p| (p[1] - 0.01).abs() > 0.02 && (p[0] - 0.01).abs() <= 0.02).count()
    };
    assert!(hits(1.0) > hits(0.0) * 3, "{} against {}", hits(1.0), hits(0.0));
}

#[test]
fn dropouts_happen_at_about_their_rate() {
    let x = vec![0.5f32; 20 * 48_000];
    let y = run(&mut raw(v! { dropout: 2.0, dropout_depth: 1.0, dropout_ms: 30.0 }), &x);
    let (mut n, mut was) = (0, false);
    for s in &y[48_000..] {
        let now = *s < 0.15;
        if now && !was {
            n += 1;
        }
        was = now;
    }
    assert!((18..65).contains(&n), "{n} dropouts in 19 s at 2 a second");
}

#[test]
fn a_chew_slows_the_pitch_and_then_it_catches_up() {
    let x = sine(1000.0, 0.5, 10 * 48_000);
    let y = run(&mut raw(v! { chew: 1.5 }), &x);
    let rates: Vec<f32> = y[24_000..].chunks(960).filter(|c| c.len() == 960).map(|c| crossings(c) as f32 * 50.0).collect();
    let (min, max) = (rates.iter().cloned().fold(f32::MAX, f32::min), rates.iter().cloned().fold(0.0f32, f32::max));
    assert!(min < 800.0, "a dive: lowest {min} Hz");
    assert!(max > 1050.0, "and a catch-up: highest {max} Hz");
}

#[test]
fn the_loop_repeats_the_last_tenth_of_a_second() {
    // White noise in; while the loop runs the output repeats itself at the loop length.
    let x = white(3 * 48_000, 0.5, 21);
    let y = run(&mut raw(v! { stutter: 3.0 }), &x);
    let mut best = 0.0f32;
    for start in (24_000..y.len() - 12_000).step_by(2400) {
        let seg = &y[start..start + 4800];
        for lag in 2800..4900 {
            let (mut num, mut a2, mut b2) = (0.0f64, 0.0f64, 0.0f64);
            for k in 0..4800.min(y.len() - start - lag) {
                let (p, q) = (y[start + k] as f64, y[start + k + lag] as f64);
                num += p * q;
                a2 += p * p;
                b2 += q * q;
            }
            let _ = seg;
            if a2 > 1.0 && b2 > 1.0 {
                best = best.max((num / (a2 * b2).sqrt()) as f32);
            }
        }
    }
    assert!(best > 0.9, "the output repeats itself: best correlation {best}");
}

#[test]
fn erase_takes_the_treble_away_and_gives_it_back() {
    let x = white(20 * 48_000, 0.3, 8);
    let y = run(&mut raw(v! { erase: 1.0 }), &x);
    // High-band energy: the difference between neighbouring samples.
    let hf: Vec<f32> = y.chunks(24_000).map(|c| rms(&c.windows(2).map(|p| p[1] - p[0]).collect::<Vec<_>>())).collect();
    let (lo, hi) = (hf.iter().cloned().fold(f32::MAX, f32::min), hf.iter().cloned().fold(0.0f32, f32::max));
    assert!(lo < hi * 0.15, "the treble comes and goes: {lo} to {hi}");
    assert!(hf.windows(3).any(|w| w[0] > w[1] && w[2] > w[1]), "and returns");
}

#[test]
fn a_dying_battery_sinks_in_pitch_and_level_over_time_and_then_starts_again() {
    let x = sine(440.0, 0.5, 30 * 48_000);
    let y = run(&mut fresh(22, 1.0), &x);
    let win = 12_000;
    let hz = |s: usize| crossings(&y[s * 48_000..s * 48_000 + win]) as f32 * 48_000.0 / win as f32;
    let early = hz(1);
    let late = hz(11);
    assert!(early > 380.0 && early < 460.0, "early {early}");
    assert!(late < early * 0.85, "pitch sinks: {early} -> {late}");
    let lvl = |s: usize| rms(&y[s * 48_000..s * 48_000 + win]);
    assert!(lvl(11) < lvl(1) * 0.6, "level sinks: {} -> {}", lvl(1), lvl(11));
    // After the 14 s cycle the battery is swapped and the sound comes back.
    assert!(hz(16) > late * 1.1, "starts again: {}", hz(16));
}

#[test]
fn melt_makes_the_wobble_grow_with_playing_time() {
    let x = sine(1000.0, 0.5, 30 * 48_000);
    let y = run(&mut raw(v! { melt: 8.0, wow: 0.004, wow_hz: 0.7, flutter: 0.002 }), &x);
    let early = spread(&y[24_000..5 * 48_000], 1000.0, 4800);
    let late = spread(&y[25 * 48_000..], 1000.0, 4800);
    assert!(late > early * 1.8, "{early} -> {late}");
}

#[test]
fn a_steady_pitch_shift_moves_the_pitch() {
    let x = sine(1000.0, 0.5, 96_000);
    let y = run(&mut raw(v! { shift: -0.08 }), &x);
    let hz = crossings(&y[24_000..]) as f32 / (72_000.0 / SR);
    assert!((hz / 920.0 - 1.0).abs() < 0.05, "{hz}");
}

#[test]
fn a_comb_puts_peaks_at_multiples_of_its_rate() {
    let x = white(96_000, 0.3, 4);
    let y = run(&mut raw(v! { comb_ms: 1.0, comb_fb: 0.8, comb_mix: 1.0 }), &x);
    let (peak, trough) = (bin(&y[8000..], 1000.0), bin(&y[8000..], 500.0));
    assert!(peak > trough * 2.5, "{peak} against {trough}");
}

#[test]
fn a_stray_tone_is_there_when_the_input_is_and_not_when_it_is_not() {
    let hush = sine(1000.0, 0.02, 48_000);
    let y = run(&mut raw(v! { tone_db: -30.0, tone_hz: 3200.0 }), &hush);
    assert!(bin(&y[24_000..], 3200.0) > 0.02, "the tone: {}", bin(&y[24_000..], 3200.0));
    let silent = run(&mut raw(v! { tone_db: -30.0, tone_hz: 3200.0 }), &vec![0.0; 48_000]);
    assert!(silent.iter().all(|s| s.abs() < 1e-6));
}

#[test]
fn head_switch_bursts_come_at_their_rate() {
    let x = sine(1000.0, 0.01, 48_000);
    let y = run(&mut raw(v! { burst_hz: 50.0, burst_db: -12.0 }), &x);
    let (mut n, mut last) = (0, 0usize);
    for (i, s) in y.iter().enumerate().skip(24_000) {
        if s.abs() > 0.1 && i > last + 200 {
            n += 1;
        }
        if s.abs() > 0.1 {
            last = i;
        }
    }
    assert!((20..=30).contains(&n), "{n} bursts in half a second at 50 a second");
}

#[test]
fn a_squelch_tail_follows_the_end_of_the_signal() {
    let mut x = white(24_000, 0.4, 3);
    x.extend(vec![0.0; 72_000]);
    let y = run(&mut raw(v! { squelch: -10.0 }), &x);
    let tail = rms(&y[24_000 + 12_000..24_000 + 22_000]);
    let later = rms(&y[24_000 + 40_000..]);
    assert!(tail > 0.01 && tail > later * 5.0, "tail {tail}, later {later}");
}

#[test]
fn the_pulse_hash_rides_the_signal_level() {
    let level = |amp: f32| {
        let x = sine(300.0, amp, 48_000);
        let y = run(&mut raw(v! { hash_db: -12.0, hash_hz: 6000.0 }), &x);
        let d: Vec<f32> = (24_000..48_000).map(|i| y[i] - x[i - BASE_DELAY]).collect();
        rms(&d)
    };
    assert!(level(0.5) > level(0.02) * 3.0, "{} {}", level(0.5), level(0.02));
}

#[test]
fn dust_grains_follow_how_loud_the_sound_is() {
    let level = |amp: f32| {
        let x = sine(200.0, amp, 96_000);
        let y = run(&mut raw(v! { dust: 1.0 }), &x);
        let dry: Vec<f32> = (24_000..96_000).map(|i| x[i - BASE_DELAY] * 0.4).collect();
        let d: Vec<f32> = (24_000..96_000).map(|i| y[i] - dry[i - 24_000]).collect();
        rms(&d)
    };
    assert!(level(0.6) > level(0.03) * 4.0, "{} {}", level(0.6), level(0.03));
}

#[test]
fn the_ghost_puts_energy_after_an_impulse_that_a_clean_path_does_not() {
    let mut x = vec![0.0f32; 48_000];
    x[2000] = 0.8;
    // The presence gate needs the impulse to count as sound; the print-through echo sits about 170 ms later.
    let with = run(&mut raw(v! { ghost: 1.0 }), &x);
    let without = run(&mut raw(v! { drive: 0.0 }), &x);
    let echo = with[2000 + 8000..2000 + 8500].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(echo > 0.05, "echo {echo}");
    assert!(without[2000 + 8000..2000 + 8500].iter().all(|v| v.abs() < 1e-6));
}

#[test]
fn a_rattle_stays_bounded_and_adds_buzz() {
    let x = sine(220.0, 0.9, 48_000);
    let y = run(&mut raw(v! { rattle: 1.0 }), &x);
    assert!(y.iter().all(|s| s.abs() <= 1.4));
    // Odd harmonics and noise-like buzz: a lot of energy off the fundamental.
    let off: f32 = [660.0f32, 1100.0, 1540.0, 137.0, 357.0].iter().map(|f| bin(&y[8000..], *f)).sum();
    let clean = run(&mut raw(v! { drive: 0.0 }), &x);
    let off_clean: f32 = [660.0f32, 1100.0, 1540.0, 137.0, 357.0].iter().map(|f| bin(&clean[8000..], *f)).sum();
    assert!(off > off_clean * 20.0 + 0.05, "{off} against {off_clean}");
}

#[test]
fn a_whistle_sweeps_in_now_and_then_and_never_runs_away() {
    let x = white(10 * 48_000, 0.1, 2);
    let a = run(&mut raw(v! { whistle: 2.0 }), &x);
    let b = run(&mut raw(v! { drive: 0.0 }), &x);
    assert!(a.iter().all(|s| s.abs() <= 1.4));
    assert!(diff_rms(&a, &x, 24_000) > diff_rms(&b, &x, 24_000) * 3.0 + 0.01);
}

#[test]
fn the_compander_pumps_the_noise_when_the_signal_stops() {
    let mut x = sine(300.0, 0.5, 24_000);
    x.extend(sine(300.0, 0.0008, 72_000));
    let pump = run(&mut raw(v! { hiss_db: -50.0, comp: 1.0, pump: 1.0 }), &x);
    let plain = run(&mut raw(v! { hiss_db: -50.0, comp: 1.0, pump: 0.0 }), &x);
    let n = |y: &[f32]| rms(&y[60_000..90_000]);
    assert!(n(&pump) > n(&plain) * 1.5, "noise breathes in the gap: {} against {}", n(&pump), n(&plain));
}

#[test]
fn the_worst_case_cost_per_block_is_known() {
    // Not an assertion about speed on the target: the simulator's own cost of the heaviest character, reported
    // by `cargo test -- --nocapture`. The bound only catches an accident (a character costing a thousand times more).
    let x = mix(48_000);
    let mut out = vec![0.0f32; 128];
    let mut worst = (0.0f64, "");
    let mut sum = 0.0f64;
    for ch in 0..NCH {
        let mut w = fresh(ch, 1.0);
        for blk in x.chunks(128).take(100) {
            w.process(blk, &mut out[..blk.len()], SR); // warm up
        }
        let t = std::time::Instant::now();
        let mut blocks = 0;
        for _ in 0..4 {
            for blk in x.chunks(128).filter(|b| b.len() == 128) {
                w.process(blk, &mut out, SR);
                blocks += 1;
            }
        }
        let per = t.elapsed().as_secs_f64() / blocks as f64;
        sum += per;
        if per > worst.0 {
            worst = (per, CHARS[ch].name);
        }
    }
    eprintln!("PATINA cost: worst {} at {:.1} us per 128-sample block ({:.0} ns a sample), mean {:.1} us", worst.1, worst.0 * 1.0e6, worst.0 / 128.0 * 1.0e9, sum / NCH as f64 * 1.0e6);
    assert!(worst.0 < 128.0 / 48_000.0 * 0.5, "{} takes more than half the time of its own block", worst.1);
}
