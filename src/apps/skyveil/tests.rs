//! Skyveil's tests. Everything here is measured on the rendered audio or on the engine's own state; nothing was heard by ear.

use super::engine::*;
use std::time::Instant;

const SR: f32 = 48_000.0;
const BLOCK: usize = 480;

fn sky(seed: u32) -> Sky {
    let mut s = Sky::new(SR, seed);
    s.fade_in = 0.5;
    s
}

/// `secs` of stereo, interleaved, in 10 ms blocks.
fn run(s: &mut Sky, secs: f32) -> Vec<f32> {
    let n = (secs * SR) as usize / BLOCK * BLOCK;
    let mut out = vec![0.0f32; n * 2];
    for ch in out.chunks_mut(BLOCK * 2) {
        s.render(ch, 2);
    }
    out
}

fn left(x: &[f32]) -> Vec<f32> {
    x.chunks(2).map(|f| f[0]).collect()
}
fn mid(x: &[f32]) -> Vec<f32> {
    x.chunks(2).map(|f| 0.5 * (f[0] + f[1])).collect()
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}
fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

/// Amplitude of the sinusoid at `hz` in `x` (a Hann-windowed Goertzel).
fn bin(x: &[f32], hz: f32, sr: f32) -> f32 {
    let w = std::f64::consts::TAU * hz as f64 / sr as f64;
    let n = x.len();
    let (mut re, mut im, mut wsum) = (0.0f64, 0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        let h = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
        re += *v as f64 * h * (w * i as f64).cos();
        im += *v as f64 * h * (w * i as f64).sin();
        wsum += h;
    }
    (2.0 * (re * re + im * im).sqrt() / wsum) as f32
}

/// The strength of everything within a relative `rel` of `centre`: the energy of one column, which is detuned by a few
/// cents against its neighbours, is spread over a small band, not on one bin.
fn band(x: &[f32], centre: f32, rel: f32) -> f32 {
    let mut f = centre * (1.0 - rel);
    let mut sum = 0.0f32;
    while f <= centre * (1.0 + rel) {
        let a = bin(x, f, SR);
        sum += a * a;
        f += 0.2;
    }
    sum.sqrt()
}

fn hz(note: f32) -> f32 {
    440.0 * 2.0f32.powf((note - 69.0) / 12.0)
}

#[test]
fn silent_until_started_then_a_whisper_swells_and_stopping_fades_to_exact_silence() {
    let mut s = Sky::new(SR, 7);
    assert!(run(&mut s, 1.0).iter().all(|v| *v == 0.0), "a sky nobody started makes no sound");
    // The audit window: the first 0.4 s after the start must already be audible, though the real fade takes seconds.
    s.start();
    let first = run(&mut s, 0.4);
    assert!(peak(&first) >= 0.002, "audible within 0.4 s of the start (peak {})", peak(&first));
    assert!(peak(&first) < 0.1, "but still a whisper (peak {})", peak(&first));
    // No click at the start: the first samples ramp up from zero.
    assert!(first[..2].iter().all(|v| v.abs() < 1.0e-3), "starts from silence");
    let step = left(&first).windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(step < 0.01, "largest step between samples at the start {step}");
    // The real fade: six seconds by default.
    let mut s = Sky::new(SR, 7);
    s.start();
    let one_s: Vec<f32> = (0..9).map(|_| rms(&mid(&run(&mut s, 1.0)))).collect();
    assert!(one_s[0] < one_s[2] && one_s[2] < one_s[4] && one_s[4] < one_s[6], "it swells: {one_s:?}");
    assert!(one_s[0] < 0.25 * one_s[8], "the first second is far below the full level: {one_s:?}");
    assert!((one_s[7] / one_s[8] - 1.0).abs() < 0.3, "and it has arrived by the seventh second: {one_s:?}");
    // Fade out: a monotone decline to exact silence in three seconds, no jump.
    s.stop();
    let out = run(&mut s, 5.0);
    let per: Vec<f32> = out.chunks(2 * SR as usize / 2).map(|c| rms(&mid(c))).collect();
    assert!(per[0] > per[1] && per[1] > per[2], "falls: {per:?}");
    assert!(out[out.len() - 2 * SR as usize..].iter().all(|v| *v == 0.0), "ends in exact silence");
    assert!(s.is_idle());
    let step = left(&out).windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(step < 0.05, "no click in the fade-out: {step}");
}

#[test]
fn stable_for_a_minute_at_both_activity_extremes_and_every_scale() {
    let mut worst_median = 0.0f64;
    for act in [0.0f32, 9.0] {
        for scale in 0..8u8 {
            let mut s = sky(3 + scale as u32);
            s.d.activity = act;
            s.d.scale = scale;
            s.d.level = 1.5;
            s.d.width = 1.0;
            s.d.sky = scale % 3;
            s.d.second = scale % 7;
            s.d.night = if scale == 3 { 1 } else { 0 };
            s.d.pulse = if scale % 2 == 0 { 1.0 } else { 0.2 };
            s.start();
            let (mut times, mut peak_all, mut energy) = (Vec::new(), 0.0f32, 0.0f64);
            for chunk in 0..12 {
                let mut buf = vec![0.0f32; BLOCK * 2];
                for _ in 0..(5.0 * SR) as usize / BLOCK {
                    let t = Instant::now();
                    s.render(&mut buf, 2);
                    times.push(t.elapsed().as_secs_f64());
                    assert!(buf.iter().all(|v| v.is_finite()), "act {act} scale {scale}: not finite");
                    let p = peak(&buf);
                    assert!(p <= 1.0, "act {act} scale {scale}: {p} above full scale after the limiter");
                    peak_all = peak_all.max(p);
                    if chunk >= 1 {
                        energy += buf.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>();
                    }
                }
            }
            assert!(energy > 1.0, "act {act} scale {scale}: the sky went silent");
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            worst_median = worst_median.max(times[times.len() / 2]);
        }
    }
    // 480 frames are 10 ms of audio: the median block must be far inside that on the Mac (a Cortex-M7 is untested).
    assert!(worst_median < 0.003, "median block {:.3} ms", worst_median * 1000.0);
    eprintln!("SKYVEIL worst median block over 16 minutes of audio: {:.3} ms for 10 ms of sound", worst_median * 1000.0);
}

#[test]
fn nothing_slows_down_when_the_levels_die_away() {
    let mut s = sky(5);
    s.d.activity = 9.0;
    s.start();
    run(&mut s, 3.0);
    let time = |s: &mut Sky| {
        let mut buf = vec![0.0f32; BLOCK * 2];
        let mut t: Vec<f64> = (0..1000)
            .map(|_| {
                let i = Instant::now();
                s.render(&mut buf, 2);
                i.elapsed().as_secs_f64()
            })
            .collect();
        t.sort_by(|a, b| a.partial_cmp(b).unwrap());
        t[t.len() / 2]
    };
    let loud = time(&mut s);
    s.d.level = 0.0;
    s.d.activity = 0.0;
    run(&mut s, 20.0);
    let quiet = time(&mut s);
    assert!(quiet < 3.0 * loud + 2.0e-5, "a block with every level at zero takes {quiet:.2e} s against {loud:.2e} s when loud: denormals?");
}

#[test]
fn loudness_is_normalised_and_the_loudest_sky_does_not_clip() {
    let rms_at = |k: f32| {
        let mut s = sky(2);
        s.d.activity = k;
        s.d.pulse = 0.0;
        s.start();
        run(&mut s, 3.0);
        let x = run(&mut s, 20.0);
        (rms(&mid(&x)), peak(&x))
    };
    let (quiet, _) = rms_at(0.0);
    let (loud, loud_peak) = rms_at(9.0);
    let ratio = loud / quiet;
    assert!((0.5..2.5).contains(&ratio), "RMS at activity 9 is {ratio:.2} times activity 0");
    assert!(loud_peak < 0.95, "peak at activity 9 and level 100%: {loud_peak}");
}

#[test]
fn pulsation_periods_are_two_to_twenty_seconds_and_the_rise_is_slower_than_the_fall() {
    let mut s = sky(11);
    s.d.activity = 3.0;
    s.d.pulse = 0.5;
    s.start();
    let mut buf = vec![0.0f32; BLOCK * 2];
    let mut e = Vec::new();
    for _ in 0..40_000 {
        s.render(&mut buf, 2);
        e.push(s.patch0().0);
    }
    // Rising crossings of 0.05 start a cycle.
    let ups: Vec<usize> = (1..e.len()).filter(|i| e[i - 1] < 0.05 && e[*i] >= 0.05).collect();
    let mut periods: Vec<f32> = ups.windows(2).map(|w| (w[1] - w[0]) as f32 * 0.01).collect();
    assert!(periods.len() >= 30, "{} cycles in 400 s", periods.len());
    periods.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = periods[periods.len() / 2];
    assert!((2.0..=20.0).contains(&median), "median period {median} s");
    let short = periods.iter().filter(|p| **p < 2.0).count();
    assert!(short == 0, "{short} cycles shorter than 2 s");
    let within = periods.iter().filter(|p| **p <= 20.0).count() as f32 / periods.len() as f32;
    assert!(within > 0.8, "{:.0}% of the periods are inside 2 to 20 s (the rest are the long dark gaps)", within * 100.0);
    // Rise and fall, measured on the shaped brightness between 10 % and 90 % in the cycles that reach full.
    let shaped: Vec<f32> = e.iter().map(|x| x * x * (3.0 - 2.0 * x)).collect();
    let (mut rises, mut falls) = (Vec::new(), Vec::new());
    for w in ups.windows(2) {
        let seg = &shaped[w[0]..w[1]];
        if seg.iter().cloned().fold(0.0f32, f32::max) < 0.99 {
            continue;
        }
        let first = |pred: &dyn Fn(f32) -> bool, from: usize| (from..seg.len()).find(|i| pred(seg[*i]));
        let top = seg.iter().position(|v| *v >= 0.99).unwrap();
        let r10 = (0..top).rev().find(|i| seg[*i] < 0.1).unwrap_or(0);
        let r90 = first(&|v| v >= 0.9, 0).unwrap();
        let last_top = seg.iter().rposition(|v| *v >= 0.99).unwrap();
        let f90 = first(&|v| v < 0.9, last_top).unwrap_or(last_top);
        let f10 = first(&|v| v < 0.1, last_top).unwrap_or(seg.len() - 1);
        rises.push((r90 - r10) as f32 * 0.01);
        falls.push((f10 - f90) as f32 * 0.01);
    }
    assert!(rises.len() >= 8, "only {} full cycles", rises.len());
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let (r, f) = (mean(&rises), mean(&falls));
    assert!(r > f + 0.05, "the rise ({r:.2} s) must be slower than the fall ({f:.2} s)");
    assert!(r < 1.3 && f > 0.6, "rise {r:.2} s, fall {f:.2} s (full slews of {RISE_S} and {FALL_S} s, 10 to 90 % of the shaped curve)");
    eprintln!("SKYVEIL pulsation: {} cycles, median {median:.1} s, rise {r:.2} s, fall {f:.2} s", periods.len() + 1);
}

/// The 3 Hz modulation of a lit patch as a fraction of its mean level, measured on the rendered audio's envelope.
fn envelope_depth_at(f3: f32, d3: f32, probe: f32) -> f32 {
    let mut s = sky(4);
    s.d.activity = 3.5;
    s.d.pulse = 1.0;
    s.d.drift = 0.0;
    s.d.sky = 0;
    s.pin_patch(f3, d3);
    s.start();
    run(&mut s, 3.0);
    let x = mid(&run(&mut s, 24.0));
    // Envelope: RMS in 10 ms windows, so 100 values a second.
    let env: Vec<f32> = x.chunks(480).map(rms).collect();
    let m = env.iter().sum::<f32>() / env.len() as f32;
    let centred: Vec<f32> = env.iter().map(|v| v - m).collect();
    bin(&centred, probe, 100.0) / m
}

#[test]
fn a_lit_patch_flickers_at_about_three_hertz_and_shallowly() {
    let on = envelope_depth_at(3.0, 0.2, 3.0);
    let off_bin = envelope_depth_at(3.0, 0.2, 4.4);
    let flat = envelope_depth_at(3.0, 0.0, 3.0);
    eprintln!("SKYVEIL 3 Hz: depth {on:.3} at 3.0 Hz, {off_bin:.3} at 4.4 Hz, {flat:.3} with the flicker off");
    assert!((0.04..0.25).contains(&on), "the flicker is shallow (up to about 20 %): {on}");
    assert!(on > 3.0 * flat.max(0.003), "and it is the flicker: {on} against {flat} without it");
    assert!(on > 3.0 * off_bin.max(0.003), "and it sits at 3 Hz: {on} against {off_bin} at 4.4 Hz");
    // A patch that flickers at 1.5 Hz shows up at 1.5 Hz instead.
    let low = envelope_depth_at(1.5, 0.2, 1.5);
    assert!(low > 0.04, "{low}");
}

#[test]
fn activity_makes_the_sky_brighter_and_move_more() {
    let measure = |k: f32| {
        let mut s = sky(8);
        s.d.activity = k;
        s.d.pulse = 0.0;
        s.d.drift = 0.5;
        s.start();
        run(&mut s, 3.0);
        let mut buf = vec![0.0f32; BLOCK * 2];
        let (mut prev, mut motion, mut n) = ([0.0f32; NCOL], 0.0f64, 0usize);
        let mut all = Vec::new();
        for i in 0..2000 {
            s.render(&mut buf, 2);
            all.extend_from_slice(&buf);
            if i % 10 == 0 {
                let now = s.view.col;
                if i > 0 {
                    motion += now.iter().zip(prev.iter()).map(|(a, b)| (a - b).abs() as f64).sum::<f64>();
                    n += 1;
                }
                prev = now;
            }
        }
        let x = mid(&all);
        // Brightness: the energy of the first difference against the energy of the signal (it follows the centroid).
        let diff: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
        (rms(&diff) / rms(&x), motion / n as f64)
    };
    let table: Vec<(f32, f32, f64)> = [0.0f32, 1.5, 3.0, 4.5, 6.0, 7.5, 9.0].iter().map(|k| { let (b, m) = measure(*k); (*k, b, m) }).collect();
    eprintln!("SKYVEIL activity -> (brightness, motion): {table:?}");
    for w in table.windows(2) {
        assert!(w[1].1 > w[0].1, "brightness must rise with activity: {:?} then {:?}", w[0], w[1]);
        assert!(w[1].2 > w[0].2, "motion must rise with activity: {:?} then {:?}", w[0], w[1]);
    }
}

#[test]
fn a_seeded_night_goes_quiet_growth_breakup_recovery_fade_in_that_order() {
    for seed in 1..=30u32 {
        let st = Story::new(seed);
        assert!(st.ends[0] > 0.1 && st.ends.windows(2).all(|w| w[1] > w[0] + 0.05) && st.ends[3] < 0.95, "seed {seed}: {:?}", st.ends);
        for len in [60.0f32, 180.0, 600.0, 1800.0] {
            let mut seen: Vec<Phase> = Vec::new();
            let mut peak_b = 0.0f32;
            let mut boost_after = 0.0f32;
            for i in 0..=4000 {
                let o = st.eval(i as f32 / 4000.0, len);
                if seen.last() != Some(&o.phase) {
                    seen.push(o.phase);
                }
                if o.phase == Phase::Breakup {
                    peak_b = peak_b.max(o.b);
                }
                if o.phase == Phase::Recovery {
                    boost_after = boost_after.max(o.boost);
                }
            }
            assert_eq!(seen, [Phase::Quiet, Phase::Growth, Phase::Breakup, Phase::Recovery, Phase::Fade], "seed {seed} len {len}");
            assert!(peak_b > 0.95 && boost_after > 0.9, "seed {seed}: breakup {peak_b}, patches wanted in recovery {boost_after}");
            // The activity climbs through the growth and is lowest at both ends.
            let k = |u: f32| st.eval(u, len).k;
            assert!(k(st.ends[1] - 0.001) > k(0.01) + 2.0, "seed {seed}");
            assert!(k(0.999) < 1.6, "seed {seed}: ends quiet ({})", k(0.999));
        }
    }
    // Different seeds are different nights, the same seed is the same one.
    let (a, b) = (Story::new(1), Story::new(2));
    assert_ne!(a.ends, b.ends);
    assert_eq!(Story::new(1).ends, a.ends);
    let ks = |s: &Story| (0..50).map(|i| s.eval(i as f32 / 50.0, 600.0).k).collect::<Vec<_>>();
    assert_ne!(ks(&a), ks(&b));
    assert_eq!(ks(&a), ks(&Story::new(1)));
}

#[test]
fn auto_night_plays_the_story_in_the_engine_deterministically_per_seed() {
    let night = |seed: u32| {
        let mut s = sky(seed);
        s.d.night = 1;
        s.start();
        let mut buf = vec![0.0f32; BLOCK * 2];
        let (mut phases, mut audio, mut k_peak, mut b_peak, mut rays) = (Vec::<usize>::new(), Vec::<f32>::new(), 0.0f32, 0.0f32, 0.0f32);
        for i in 0..6400 {
            s.render(&mut buf, 2);
            if let Some(p) = s.view.phase {
                if phases.last() != Some(&p.index()) {
                    phases.push(p.index());
                }
            }
            if i % 7 == 0 {
                audio.extend_from_slice(&buf[..8]);
            }
            k_peak = k_peak.max(s.view.k);
            b_peak = b_peak.max(s.view.b);
            rays = rays.max(s.view.ray.iter().map(|r| r[1]).fold(0.0, f32::max));
        }
        (phases, audio, k_peak, b_peak, rays, s.view.k, s.view.patch_w)
    };
    let a = night(5);
    assert_eq!(a.0, [0, 1, 2, 3, 4], "the engine's phase sequence over a one minute night");
    assert!(a.2 > 7.5 && a.3 > 0.95, "the breakup brightens the sky: activity {} breakup {}", a.2, a.3);
    assert!(a.4 > 0.1, "and throws rays ({})", a.4);
    assert!(a.5 < 2.5, "the night ends quiet ({})", a.5);
    let again = night(5);
    assert_eq!(a.1, again.1, "the same seed renders the same night, sample for sample");
    let other = night(6);
    assert_ne!(a.1, other.1, "another seed is another night");
}

#[test]
fn a_breakup_brightens_fast_throws_rays_and_dies_into_pulsation() {
    let mut s = sky(9);
    s.d.activity = 2.5;
    s.start();
    run(&mut s, 5.0);
    let (k0, b0) = (s.view.k, s.view.b);
    assert!(b0 < 0.01 && k0 < 3.0);
    s.breakup();
    let mut buf = vec![0.0f32; BLOCK * 2];
    let (mut t90, mut ray_seen, mut k_max) = (None, 0.0f32, 0.0f32);
    for i in 0..1500 {
        s.render(&mut buf, 2);
        if t90.is_none() && s.view.b > 0.9 {
            t90 = Some(i as f32 * 0.01);
        }
        ray_seen = ray_seen.max(s.view.ray.iter().map(|r| r[1]).fold(0.0, f32::max));
        k_max = k_max.max(s.view.k);
    }
    assert!(t90.unwrap() < 1.0, "the brightening takes under a second ({t90:?})");
    assert!(ray_seen > 0.1, "rays: {ray_seen}");
    assert!(k_max > k0 + 4.0, "the whole sky brightens: {k0} to {k_max}");
    run(&mut s, 40.0);
    assert!(s.view.b < 0.05 && (s.view.k - 2.5).abs() < 0.5, "back to {}, breakup {}", s.view.k, s.view.b);
    assert!(s.view.patch_w > 0.3, "and the patches are the sky's way of moving again ({})", s.view.patch_w);
}

#[test]
fn the_sky_field_pans_the_light_across_the_stereo_image_in_linked_mode() {
    let measure = |mode: u8, width: f32| {
        let mut s = sky(12);
        s.d.activity = 4.0;
        s.d.drift = 1.0;
        s.d.pulse = 0.0;
        s.d.sky = mode;
        s.d.width = width;
        s.start();
        run(&mut s, 3.0);
        let x = run(&mut s, 40.0);
        let (mut side, mut mid_e) = (0.0f64, 0.0f64);
        for f in x.chunks(2) {
            let (m, d) = ((f[0] + f[1]) as f64 * 0.5, (f[0] - f[1]) as f64 * 0.5);
            mid_e += m * m;
            side += d * d;
        }
        // The balance of left against right in 100 ms windows: how far it travels.
        let bal: Vec<f32> = x.chunks(9600).map(|c| {
            let (l, r): (f64, f64) = c.chunks(2).fold((0.0, 0.0), |a, f| (a.0 + (f[0] * f[0]) as f64, a.1 + (f[1] * f[1]) as f64));
            ((l - r) / (l + r + 1e-12)) as f32
        }).collect();
        let m = bal.iter().sum::<f32>() / bal.len() as f32;
        let sd = (bal.iter().map(|b| (b - m) * (b - m)).sum::<f32>() / bal.len() as f32).sqrt();
        ((side / mid_e) as f32, sd)
    };
    let (mono, _) = measure(1, 0.0);
    let (off, off_sd) = measure(0, 1.0);
    let (linked, linked_sd) = measure(1, 1.0);
    let (mirror, _) = measure(2, 1.0);
    eprintln!("SKYVEIL side/mid: width 0 {mono:.5}, off {off:.3}, linked {linked:.3}, mirror {mirror:.3}; balance travel: off {off_sd:.3}, linked {linked_sd:.3}");
    assert!(mono < 1.0e-6, "width 0 is mono ({mono})");
    assert!(linked > 1.3 * off, "linked is wider than off: {linked} against {off}");
    assert!(off > mono + 0.005, "off at full width is still stereo");
    assert!(mirror > 1.3 * off, "mirror spreads outward too: {mirror}");
    assert!(linked_sd > 1.5 * off_sd, "the light travels: left-right balance moves by {linked_sd} (linked) against {off_sd} (off)");
}

#[test]
fn the_colours_carry_energy_in_their_own_places() {
    let render = |colour: f32| {
        let mut s = sky(21);
        s.d.activity = 3.5;
        s.d.pulse = 0.0;
        s.d.drift = 0.2;
        s.d.colour = colour;
        s.start();
        run(&mut s, 3.0);
        let x = mid(&run(&mut s, 8.0));
        let red = {
            let list = s.pitch_list();
            hz(list[(0.68 * list.len() as f32) as usize])
        };
        (x, red)
    };
    let root = hz(40.0);
    let (purple_sky, red_f) = render(-1.0);
    let (red_sky, _) = render(1.0);
    let (green_sky, _) = render(0.0);
    let pur = |x: &[f32]| band(x, root * 2.0f32.powf(0.5), 0.004);
    let rd = |x: &[f32]| band(x, red_f, 0.004);
    eprintln!("SKYVEIL colours: purple band {:.5} (purple sky) {:.5} (red sky); red band {:.5} (red sky) {:.5} (purple sky)", pur(&purple_sky), pur(&red_sky), rd(&red_sky), rd(&purple_sky));
    assert!(pur(&purple_sky) > 2.5 * pur(&red_sky), "the purple low edge belongs to the purple end of COLOUR");
    assert!(rd(&red_sky) > 1.8 * rd(&purple_sky), "the red glassy partials belong to the red end");
    // The green body sits on the chord's own pitches (minor: 0 3 7 10 on top of the 2) and not between them.
    let on = band(&green_sky, root * 2.0f32.powf(7.0 / 12.0), 0.004) + band(&green_sky, root * 2.0f32.powf(3.0 / 12.0), 0.004);
    let between = band(&green_sky, root * 2.0f32.powf(8.5 / 12.0), 0.004) + band(&green_sky, root * 2.0f32.powf(5.4 / 12.0), 0.004);
    assert!(on > 6.0 * between, "body on the scale: {on} against {between} between its notes");
    // The purple layer sits below the root's octave and the red above the body's middle.
    assert!(red_f > 4.0 * root, "red partials are high ({red_f} Hz)");
}

#[test]
fn the_root_the_scale_and_a_second_note_set_the_pitches_and_changing_them_glides() {
    for scale in 0..8u8 {
        for second in [0u8, 2] {
            let mut s = sky(1);
            s.d.scale = scale;
            s.d.second = second;
            s.start();
            run(&mut s, 0.1);
            let list = s.pitch_list().to_vec();
            assert!(!list.is_empty() && list.len() <= 64, "scale {scale}: {} pitches", list.len());
            assert!(list.windows(2).all(|w| w[1] > w[0]), "ascending");
            assert!(list.iter().all(|p| *p >= 27.9 && *p <= 115.0), "{list:?}");
            for k in 0..NCOL {
                let p = s.column_pitch(k);
                assert!(list.iter().any(|q| (q - p).abs() < 0.2), "scale {scale} column {k} at {p} is on no pitch of {list:?}");
            }
            let cols: Vec<f32> = (0..NCOL).map(|k| s.column_pitch(k)).collect();
            assert!(cols.windows(2).all(|w| w[1] > w[0] - 0.3), "low on the left, high on the right: {cols:?}");
            if second == 2 && scale == 2 {
                assert!(list.iter().any(|p| (p - 44.0).rem_euclid(12.0) < 0.01 || (p - 44.0).rem_euclid(12.0) > 11.99), "the major third's own notes are in the set");
            }
        }
    }
    // Moving the root glides: halfway through, the pitches are between the old and the new.
    let mut s = sky(1);
    s.d.root = 40.0;
    s.start();
    run(&mut s, 0.1);
    let before: Vec<f32> = (0..NCOL).map(|k| s.column_pitch(k)).collect();
    s.d.root = 47.0;
    run(&mut s, 1.0);
    let mid_way: Vec<f32> = (0..NCOL).map(|k| s.column_pitch(k)).collect();
    run(&mut s, 20.0);
    let after: Vec<f32> = (0..NCOL).map(|k| s.column_pitch(k)).collect();
    let moved = (0..NCOL).filter(|k| (mid_way[*k] - before[*k]).abs() > 0.1 && (after[*k] - mid_way[*k]).abs() > 0.1).count();
    assert!(moved >= 16, "{moved} of {NCOL} columns are in flight after a second, not jumping");
    assert!(s.view.root > 46.9, "the root arrived: {}", s.view.root);
}

#[test]
fn the_hands_raise_the_activity_tilt_the_colour_and_a_quick_approach_throws_a_ray() {
    let mut s = sky(14);
    s.d.activity = 1.0;
    s.d.pulse = 0.0;
    s.start();
    run(&mut s, 4.0);
    let k0 = s.view.k;
    s.d.hands[0] = 1.0;
    run(&mut s, 6.0);
    assert!(s.view.k > k0 + 5.0, "the left hand adds activity: {k0} to {}", s.view.k);
    s.d.hands[0] = 0.0;
    run(&mut s, 8.0);
    assert!(s.view.k < k0 + 1.0, "and lets go: {}", s.view.k);
    // The right hand coming in fast flares a ray.
    let mut seen = 0.0f32;
    let mut buf = vec![0.0f32; BLOCK * 2];
    for i in 0..60 {
        s.d.hands[1] = (i as f32 * 0.25).min(1.0);
        s.render(&mut buf, 2);
        seen = seen.max(s.view.ray.iter().map(|r| r[1]).fold(0.0, f32::max));
    }
    assert!(seen > 0.05, "a ray flared ({seen})");
    // A flare by itself: it comes up, flickers and dies.
    let mut s = sky(15);
    s.d.activity = 1.0;
    s.start();
    run(&mut s, 2.0);
    s.flare(0.5);
    let mut peak_ray = 0.0f32;
    for _ in 0..50 {
        s.render(&mut buf, 2);
        peak_ray = peak_ray.max(s.view.ray[0][1]);
    }
    assert!(peak_ray > 0.1);
    run(&mut s, 6.0);
    assert!(s.view.ray.iter().all(|r| r[1] < 1.0e-3), "it dies away");
}

// ---------------------------------------------------------------------------------------------------------------
// The app around the engine: pads, notes, PLAY, the settings, the panel, leaving, real-time safety.
// ---------------------------------------------------------------------------------------------------------------

mod app {
    use super::super::*;
    use crate::app::{App, Input, SlintExtra};
    use crate::apps::studio::tests::alloc_guard;
    use crate::audio::AudioProcessor;
    use crate::audio_bus::AudioBus;
    use crate::mixer_bus::MixerBus;
    use crate::modbus::ModBus;
    use std::sync::Arc;

    fn new() -> (SkyveilApp, Box<dyn AudioProcessor>) {
        let mut a = SkyveilApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
        let p = a.audio_processor().unwrap();
        (a, p)
    }
    fn blocks(p: &mut Box<dyn AudioProcessor>, n: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(n * 1024);
        let mut buf = vec![0.0f32; 1024];
        for _ in 0..n {
            p.process(&mut buf, 2, 48_000.0);
            out.extend_from_slice(&buf);
        }
        out
    }
    fn pad(i: usize) -> Input {
        Input { grid: std::array::from_fn(|k| k == i), ..Default::default() }
    }
    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn opened_it_is_silent_and_says_how_to_start_it() {
        let (mut a, mut p) = new();
        a.on_enter();
        for _ in 0..5 {
            a.tick(&Input::default());
        }
        let out = blocks(&mut p, 200);
        assert!(out.iter().all(|v| *v == 0.0), "Skyveil plays by itself when opened");
        assert_eq!(a.running(), Some(false));
        let SlintExtra::Szyk(x) = a.slint_extra() else { panic!("the panel") };
        assert_eq!(x.status, "SILENT");
        assert!(x.labels[3].contains("PRESS A PAD"), "{:?}", x.labels);
    }

    #[test]
    fn a_pad_starts_the_sky_within_the_audit_window_and_letting_go_does_not_stop_it() {
        let (mut a, mut p) = new();
        a.on_enter();
        a.tick(&pad(12));
        let first = blocks(&mut p, 36);
        assert!(peak(&first) >= 0.002, "audible at defaults within 36 blocks: {}", peak(&first));
        for _ in 0..3 {
            a.tick(&Input::default());
        }
        assert_eq!(a.running(), Some(true));
        let later = blocks(&mut p, 400);
        assert!(peak(&later[later.len() / 2..]) > peak(&first), "it keeps swelling after the pad is up");
        assert!(later.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        // Both ears get a sound and they are not the same sound.
        let diff = later.chunks(2).map(|f| (f[0] - f[1]).abs()).fold(0.0f32, f32::max);
        assert!(diff > 0.001, "stereo: {diff}");
    }

    #[test]
    fn a_tap_shorter_than_a_block_still_starts_it() {
        let (mut a, mut p) = new();
        a.tick(&pad(13));
        a.tick(&Input::default());
        assert!(peak(&blocks(&mut p, 30)) >= 0.002);
    }

    #[test]
    fn pads_and_notes_set_the_root_and_it_glides_there() {
        let (mut a, mut p) = new();
        // The Root setting is moved into the song key like every pad instrument's (A is already in C major's pentatonic).
        let set = crate::song_key::pad_root(45) as f32;
        let root = |a: &SkyveilApp| a.host.scope[S_ROOT].get();
        a.tick(&pad(12));
        blocks(&mut p, 20);
        assert!((root(&a) - set).abs() < 0.5, "the lowest pad is the Root setting: {} against {set}", root(&a));
        // Top-right pad: three octaves of minor pentatonic up (36 semitones).
        a.tick(&Input::default());
        a.tick(&pad(3));
        blocks(&mut p, 20);
        let early = root(&a);
        assert!(early > set && early < set + 30.0, "on its way, not there: {early}");
        blocks(&mut p, 1500);
        let top = (set + 36.0).min(84.0);
        assert!((root(&a) - top).abs() < 0.5, "arrived at {top}: {}", root(&a));
        // A routed note sets it too.
        let mut keys = Input::default();
        keys.midi_keys.0[52] = 100;
        a.tick(&keys);
        blocks(&mut p, 1500);
        assert!((root(&a) - 52.0).abs() < 0.5, "{}", root(&a));
        // The Root setting moved: the drone follows it.
        a.tick(&Input::default());
        a.host.params.set(P_ROOT, 33.0);
        blocks(&mut p, 1500);
        assert!((root(&a) - crate::song_key::pad_root(33) as f32).abs() < 0.5, "{}", root(&a));
    }

    #[test]
    fn play_starts_and_stops_it_and_leaving_fades_it_out() {
        let (mut a, mut p) = new();
        a.toggle_running();
        assert_eq!(a.running(), Some(true));
        assert!(peak(&blocks(&mut p, 36)) >= 0.002, "PLAY alone raises the sky");
        blocks(&mut p, 300);
        a.toggle_running();
        assert_eq!(a.running(), Some(false));
        let out = blocks(&mut p, 600);
        assert!(out[out.len() - 2000..].iter().all(|v| *v == 0.0), "PLAY again fades it out to silence");
        // Leaving does the same, and the app does not keep itself running when left.
        a.tick(&pad(14));
        blocks(&mut p, 100);
        assert!(!a.self_running());
        a.on_exit();
        assert_eq!(a.running(), Some(false));
        let out = blocks(&mut p, 600);
        assert!(out[out.len() - 2000..].iter().all(|v| *v == 0.0));
        // And it can be raised again afterwards.
        a.tick(&pad(12));
        assert!(peak(&blocks(&mut p, 36)) >= 0.002);
        a.silence();
        assert_eq!(a.running(), Some(false));
    }

    #[test]
    fn l1_with_left_and_right_moves_activity_and_the_dpad_alone_moves_the_picked_row() {
        let (mut a, _p) = new();
        let before = a.host.params.get(P_ACTIVITY);
        a.tick(&Input { shoulders: [true, false], nav_x: 1, knob2: 1, ..Default::default() });
        assert_eq!(a.host.params.get(P_ACTIVITY), before + 0.5);
        assert_eq!(a.slint_selected(), 0, "L1 did not move the selection");
        a.tick(&Input { navigation_steps: 1, ..Default::default() });
        a.tick(&Input { nav_x: 1, knob2: 1, ..Default::default() });
        assert_eq!(a.host.params.get(P_DRIFT), 45.0, "left and right change the picked row (Drift)");
        assert_eq!(a.host.params.get(P_ACTIVITY), before + 0.5);
        a.tick(&Input { knob1_press: true, ..Default::default() });
        assert_eq!(a.host.params.get(P_DRIFT), 40.0, "SELECT puts it back");
    }

    #[test]
    fn a_stick_click_is_a_breakup_and_the_hands_move_the_sky() {
        let (mut a, mut p) = new();
        a.tick(&pad(12));
        blocks(&mut p, 600);
        a.tick(&Input::default());
        let k0 = a.host.scope[S_K].get();
        a.tick(&Input { stick_click: true, ..Default::default() });
        a.tick(&Input::default());
        blocks(&mut p, 120);
        assert!(a.host.scope[S_B].get() > 0.9, "breakup {}", a.host.scope[S_B].get());
        assert!(a.host.scope[S_K].get() > k0 + 3.0);
        blocks(&mut p, 4000);
        let calm = a.host.scope[S_K].get();
        a.tick(&Input { hands: [1.0, 0.0], ..Default::default() });
        blocks(&mut p, 700);
        assert!(a.host.scope[S_K].get() > calm + 3.0, "the left hand brings the sky up: {calm} to {}", a.host.scope[S_K].get());
    }

    #[test]
    fn the_panel_is_the_sound_four_dials_a_picture_and_no_knob() {
        let (mut a, mut p) = new();
        a.tick(&pad(12));
        a.tick(&Input::default());
        blocks(&mut p, 1500);
        let SlintExtra::Szyk(x) = a.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.title.as_str(), x.dials.len(), x.paths.len()), (21, "SKYVEIL", 4, 4));
        assert_eq!(x.values.len(), 32 * 4 + 6 * 4 + 4 * 3 + 4, "the picture's numbers");
        assert!(x.values.iter().all(|v| v.is_finite()));
        let lit: Vec<&str> = x.dials.iter().filter(|d| d.lit).map(|d| d.setting.as_str()).collect();
        assert_eq!(lit, ["Activity"]);
        assert_eq!(x.status, "SOUNDING");
        assert!(["ARC", "BAND", "PULSATING PATCHES", "RAYS", "BREAKUP", "CORONA"].contains(&x.labels[1].as_str()), "{:?}", x.labels);
        // The columns on the screen are the columns of the sound: the first one is the loudest end of the sky.
        let cols: Vec<f32> = (0..32).map(|c| x.values[c * 4]).collect();
        assert!(cols.iter().any(|g| *g > 0.2), "some column is lit: {cols:?}");
        assert!(cols[0] > cols[31], "a quiet sky is lowest-pitched first: {cols:?}");
        // The menu lists every setting.
        a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(matches!(a.slint_extra(), SlintExtra::None));
        assert_eq!(a.slint_rows().len(), 13);
        let text: String = a.slint_rows().into_iter().flat_map(|(l, v, _)| [l, v]).chain([a.hint()]).collect::<Vec<_>>().join(" ").to_lowercase();
        assert!(!text.contains("knob") && !text.contains("k1") && !text.contains("k2"), "{text}");
    }

    #[test]
    fn every_setting_has_its_own_range_and_a_night_can_be_chosen() {
        let (a, _p) = new();
        let rows = a.slint_rows();
        let labels: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(labels, ["Activity", "Drift", "Pulse", "Colour", "Width", "Sky", "Scale", "Root", "Second", "Night", "Seed", "Level", "Preset"]);
        a.host.params.set(P_NIGHT, 2.0);
        assert_eq!(a.host.params.text(P_NIGHT), "AUTO 3 MIN");
        a.host.params.set(P_COLOUR, -40.0);
        assert_eq!(a.host.params.text(P_COLOUR), "PURPLE 40%");
        a.host.params.set(P_COLOUR, 0.0);
        assert_eq!(a.host.params.text(P_COLOUR), "GREEN");
    }

    #[test]
    fn the_audio_path_allocates_nothing_starting_playing_breaking_up_changing_the_scale_and_stopping() {
        let (mut a, mut p) = new();
        let mut buf = vec![0.0f32; 1024];
        let (_, n) = alloc_guard::count(|| std::hint::black_box(Vec::<u8>::with_capacity(64)));
        assert!(n >= 1, "the counting allocator is live");
        // Warm the processor, then count.
        p.process(&mut buf, 2, 48_000.0);
        let mut calls = 0;
        let mut step = |a: &mut SkyveilApp, p: &mut Box<dyn AudioProcessor>, input: &Input, tweak: &dyn Fn(&SkyveilApp), n: usize| {
            a.tick(input);
            tweak(a);
            for _ in 0..n {
                calls += alloc_guard::count(|| p.process(&mut buf, 2, 48_000.0)).1;
            }
        };
        step(&mut a, &mut p, &pad(12), &|_| {}, 3);
        step(&mut a, &mut p, &Input::default(), &|a| a.host.params.set(P_ACTIVITY, 9.0), 300);
        step(&mut a, &mut p, &Input { stick_click: true, hands: [1.0, 1.0], ..Default::default() }, &|a| a.host.params.set(P_NIGHT, 1.0), 300);
        step(&mut a, &mut p, &pad(3), &|a| { a.host.params.set(P_SCALE, 5.0); a.host.params.set(P_SECOND, 4.0); }, 100);
        let mut keys = Input::default();
        keys.midi_keys.0[50] = 90;
        step(&mut a, &mut p, &keys, &|a| a.host.params.set(P_SEED, 33.0), 100);
        a.silence();
        step(&mut a, &mut p, &Input::default(), &|_| {}, 600);
        step(&mut a, &mut p, &pad(5), &|_| {}, 100);
        assert_eq!(calls, 0, "allocator calls on the audio thread");
    }

    #[test]
    fn the_whole_registered_app_builds_and_the_manifest_names_match() {
        let m = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/apps/skyveil/manifest.toml")).unwrap();
        assert!(m.contains(&format!("id = \"{ID}\"")) && m.contains(&format!("name = \"{NAME}\"")));
        assert!(m.contains("audio_outputs = [\"Skyveil\"]"));
    }
}
