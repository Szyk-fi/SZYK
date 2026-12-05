//! Leviathan's tests: real audio out of the real processor, driven the way the shell drives it.

use super::engine::*;
use super::params::*;
use super::*;
use crate::app::{App, Input};
use crate::audio::AudioProcessor;

fn app() -> LeviathanApp {
    let mut a = LeviathanApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    a.slide = None; // these drive the app and its audio; the slide has its own tests below
    a
}

fn pads(on: &[usize]) -> Input {
    Input { grid: std::array::from_fn(|i| on.contains(&i)), ..Default::default() }
}

/// `blocks` stereo blocks of `n` frames; returns (left, right).
fn run(p: &mut Box<dyn AudioProcessor>, blocks: usize, n: usize) -> (Vec<f32>, Vec<f32>) {
    let mut buf = vec![0.0f32; n * 2];
    let (mut l, mut r) = (Vec::with_capacity(blocks * n), Vec::with_capacity(blocks * n));
    for _ in 0..blocks {
        p.process(&mut buf, 2, 48_000.0);
        for f in buf.chunks(2) {
            l.push(f[0]);
            r.push(f[1]);
        }
    }
    (l, r)
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

/// 4x band-limited reconstruction (64-tap windowed sinc per phase): the peak a DAC would actually draw.
fn true_peak(x: &[f32]) -> f32 {
    let mut m = peak(x);
    let half = 32i64;
    for i in half as usize..x.len().saturating_sub(half as usize) {
        for ph in 1..4 {
            let t = ph as f32 / 4.0;
            let mut acc = 0.0f32;
            for k in -half + 1..=half {
                let d = t - k as f32;
                let sinc = (std::f32::consts::PI * d).sin() / (std::f32::consts::PI * d);
                let w = 0.5 + 0.5 * (std::f32::consts::PI * d / (half as f32 + 1.0)).cos();
                acc += x[(i as i64 + k) as usize] * sinc * w;
            }
            m = m.max(acc.abs());
        }
    }
    m
}

/// Energy of `x` in the band `lo..hi` Hz against its total, by a Hann-windowed DFT at 0.25 Hz resolution.
fn band_share(x: &[f32], lo: f32, hi: f32) -> f32 {
    let n = x.len();
    let w: Vec<f32> = x.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())).collect();
    let mut band = 0.0f64;
    let mut f = lo;
    while f < hi {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        let k = std::f64::consts::TAU * f as f64 / 48_000.0;
        for (i, v) in w.iter().enumerate() {
            re += *v as f64 * (k * i as f64).cos();
            im -= *v as f64 * (k * i as f64).sin();
        }
        band += re * re + im * im;
        f += 0.25;
    }
    // Parseval over the n-point DFT (bins 48000 / n Hz apart, 0.25 Hz for 4 s): both sides of the band, all of it
    let total: f64 = n as f64 * w.iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
    let band = 2.0 * band;
    (band / total.max(1e-30)) as f32
}

fn set(a: &LeviathanApp, i: usize, v: f32) {
    a.host.params.set(i, v);
}

#[test]
fn a_held_pad_sounds_and_a_released_one_goes_quiet() {
    let mut a = app();
    let mut p = a.audio_processor().unwrap();
    a.tick(&pads(&[12]));
    let (l, r) = run(&mut p, 100, 512);
    assert!(peak(&l) > 0.05 && peak(&r) > 0.05, "a held pad is audible: {}", peak(&l));
    assert!(l.iter().chain(r.iter()).all(|v| v.is_finite()));
    a.tick(&Input::default());
    set(&a, REVERB, 0.0);
    let _ = run(&mut p, 600, 512); // the release (2.5 s) and the room
    let (l, _) = run(&mut p, 20, 512);
    assert!(peak(&l) < 1.0e-3, "let go, it dies away: {}", peak(&l));
}

#[test]
fn pads_are_the_scale_from_root_bottom_left_lowest() {
    let sub_hz = |pad: usize| {
        let mut a = app();
        let mut p = a.audio_processor().unwrap();
        a.tick(&pads(&[pad]));
        run(&mut p, 10, 512);
        a.host.scope[S_SUBHZ].get()
    };
    let (low, next) = (sub_hz(12), sub_hz(13));
    // Root E1 (41.2 Hz), natural minor: the second pad is F#1
    assert!((low - 41.2).abs() < 0.5, "the bottom-left pad is Root: {low}");
    assert!((next / low - 2f32.powf(2.0 / 12.0)).abs() < 0.01, "the next pad is a whole tone up: {next}");
}

/// The hottest the app can be made: every layer, macro and the output at full, six pads at once, every preset.
#[test]
fn the_hottest_settings_and_every_preset_stay_below_full_scale_even_between_samples() {
    let mut worst = 0.0f32;
    for k in 0..presets::ALL.len() + 1 {
        let mut a = app();
        if k < presets::ALL.len() {
            for (i, v) in presets::ALL[k].vals.iter() {
                a.host.params.set_norm(*i, *v);
            }
        } else {
            for i in [SIZE, DREAD, IMPACT, RISE, DROP, SUB, BOOM, BODY, VOICES, SPREAD, RESO, ENV_AMT, BARK, GRIT, DRIVE, FOLD, AIR, HIT, CRACK, REVERB, params::WIDTH, PRESSURE] {
                a.host.params.set_norm(i, 1.0);
            }
        }
        set(&a, OUTPUT, 100.0);
        let mut p = a.audio_processor().unwrap();
        let mut held = pads(&[12, 13, 14, 15, 8, 9]);
        held.pad_pressure = [1.0; 16];
        held.stick_click = true;
        a.tick(&held);
        held.stick_click = false;
        let (l, r) = run(&mut p, 120, 512);
        a.tick(&Input { shoulders: [true, false], ..held.clone() });
        let (l2, r2) = run(&mut p, 120, 512);
        for x in [&l, &r, &l2, &r2] {
            assert!(x.iter().all(|v| v.is_finite()));
            let tp = true_peak(x);
            worst = worst.max(tp);
            assert!(tp < 1.0, "case {k}: true peak {tp}");
        }
        assert!(peak(&l) > 0.1, "case {k} is loud: {}", peak(&l));
    }
    eprintln!("hottest true peak {worst:.4}");
}

#[test]
fn nothing_below_the_safety_floor_reaches_the_speakers() {
    // A sub drop down to the floor from the lowest Root, with the impact and grit on: the worst case for infrasound.
    let mut a = app();
    set(&a, ROOT, 16.0);
    set(&a, SUB_FALL, 3.0);
    set(&a, FALL_TIME, 0.5);
    set(&a, BOOM, 60.0);
    set(&a, HIT, 100.0);
    set(&a, FLOOR, 25.0);
    let mut p = a.audio_processor().unwrap();
    a.tick(&pads(&[12]));
    run(&mut p, 40, 512);
    let (l, _) = run(&mut p, 375, 512); // 4 s
    let share = band_share(&l, 1.0, 15.0);
    eprintln!("energy 1-15 Hz: {:.1} dB of the total", 10.0 * share.max(1e-12).log10());
    assert!(share < 1.0e-4, "below 15 Hz is at least 40 dB down: {share}");
    // and the filter alone: the 8-pole Butterworth at 25 Hz takes 10 Hz down by more than 60 dB
    let mut s = [crate::apps::leviathan::dsp::Svf::default(); 4];
    let q = [0.509_795_6, 0.601_344_9, 0.899_976_2, 2.562_915_4];
    for k in 0..4 {
        s[k].set(25.0, q[k], 48_000.0);
    }
    let x: Vec<f32> = (0..96_000)
        .map(|i| {
            let mut v = (std::f32::consts::TAU * 10.0 * i as f32 / 48_000.0).sin();
            for f in s.iter_mut() {
                v = f.hp(v);
            }
            v
        })
        .collect();
    assert!(peak(&x[48_000..]) < 1.0e-3, "10 Hz through the floor: {}", peak(&x[48_000..]));
}

#[test]
fn below_the_crossover_the_output_is_mono() {
    let mut a = app();
    set(&a, params::WIDTH, 100.0);
    set(&a, SIZE, 100.0);
    set(&a, SPREAD, 50.0);
    set(&a, REVERB, 100.0);
    let mut p = a.audio_processor().unwrap();
    a.tick(&pads(&[12, 14]));
    run(&mut p, 40, 512);
    let (l, r) = run(&mut p, 200, 512);
    // both through a 4-pole low-pass at 50 Hz (well under the 120 Hz crossover)
    let lp = |x: Vec<f32>| {
        let mut s = [super::dsp::Svf::new(50.0, 0.54, 48_000.0), super::dsp::Svf::new(50.0, 1.31, 48_000.0)];
        x.into_iter().map(|v| { let t = s[0].lp(v); s[1].lp(t) }).collect::<Vec<f32>>()
    };
    let mid = lp(l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect());
    let side = lp(l.iter().zip(&r).map(|(a, b)| 0.5 * (a - b)).collect());
    let ratio = rms(&side) / rms(&mid);
    eprintln!("side / mid under 50 Hz: {:.1} dB", 20.0 * ratio.log10());
    assert!(ratio < 0.03, "under the crossover the side is at least 30 dB down: {ratio}");
    // and above it the stack really is wide
    let wide = rms(&l.iter().zip(&r).map(|(a, b)| 0.5 * (a - b)).collect::<Vec<_>>()) / rms(&l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect::<Vec<_>>());
    assert!(wide > 0.1, "the high band is stereo: {wide}");
}

#[test]
fn no_dc_and_the_same_seed_gives_the_same_sound_at_any_block_size() {
    let render = |block: usize| {
        let mut a = app();
        set(&a, BOOM, 80.0);
        set(&a, GRIT, 100.0);
        let mut p = a.audio_processor().unwrap();
        a.tick(&pads(&[12, 15]));
        let total = 512 * 280;
        run(&mut p, total / block, block).0
    };
    let a = render(512);
    let b = render(512);
    let c = render(64);
    assert_eq!(a, b, "deterministic");
    assert_eq!(a.len(), c.len());
    assert!(a.iter().zip(&c).all(|(x, y)| (x - y).abs() < 1.0e-6), "block-size invariant");
    let mean = a[48_000..].iter().map(|v| *v as f64).sum::<f64>() / (a.len() - 48_000) as f64;
    assert!(mean.abs() < 1.0e-3, "no DC: {mean}");
}

#[test]
fn the_audio_thread_allocates_nothing() {
    let mut a = app();
    let mut p = a.audio_processor().unwrap();
    let mut buf = vec![0.0f32; 1024];
    let mut held = pads(&[12, 13, 14]);
    held.stick_click = true;
    set(&a, SCORE, 1.0);
    a.tick(&held);
    let mut rest = 0;
    for blk in 0..400 {
        if blk == 200 {
            a.tick(&Input { shoulders: [true, false], ..pads(&[12]) });
        }
        let (_, n) = crate::apps::studio::tests::alloc_guard::count(|| p.process(&mut buf, 2, 48_000.0));
        if blk > 2 {
            rest += n;
        }
    }
    assert_eq!(rest, 0, "process called the allocator {rest} times");
}

#[test]
fn drop_lowers_every_pitch_by_the_drop_and_stops_at_the_floor() {
    let mut a = app();
    set(&a, ROOT, 40.0); // E2, so an octave down is still above the floor
    set(&a, DROP, 1.0);
    set(&a, FALL_TIME, 0.5);
    let mut p = a.audio_processor().unwrap();
    a.tick(&pads(&[12]));
    run(&mut p, 10, 512);
    let before = a.host.scope[S_SUBHZ].get();
    a.tick(&Input { shoulders: [true, false], ..pads(&[12]) });
    run(&mut p, 100, 512);
    let after = a.host.scope[S_SUBHZ].get();
    assert!((after / before - 0.5).abs() < 0.01, "one octave down: {before} -> {after}");
    set(&a, DROP, 3.0);
    a.tick(&pads(&[12]));
    run(&mut p, 1, 512); // the audio thread sees L1 let go before it is pressed again
    a.tick(&Input { shoulders: [true, false], ..pads(&[12]) });
    run(&mut p, 100, 512);
    assert!((a.host.scope[S_SUBHZ].get() - 25.0).abs() < 0.1, "three octaves below E2 (10 Hz) stops at the 25 Hz floor");
}

#[test]
fn the_platter_is_the_tape_its_speed_is_the_pitch() {
    // the speed itself
    let mut t = Tape::new();
    let at = |rpm: f32, touched: bool| Reading { present: true, touched, velocity: crate::platter::rpm_to_rads(rpm) as f32, ..Default::default() };
    assert_eq!(t.step(&at(RPM_33F * 1.01, false)), 1.0, "untouched at speed: exactly in tune");
    assert!((t.step(&at(RPM_33F * 0.5, true)) - 0.5).abs() < 1e-3, "a hand slowing it to half: half the pitch");
    assert!((t.step(&at(RPM_33F * 0.8, false)) - 0.8).abs() < 1e-3, "let go, it follows the platter back up");
    assert_eq!(t.step(&at(RPM_33F, false)), 1.0);
    // through the app: the sub's frequency follows
    let mut a = app();
    let mut p = a.audio_processor().unwrap();
    a.tick(&pads(&[12]));
    run(&mut p, 10, 512);
    let f1 = a.host.scope[S_SUBHZ].get();
    let mut slow = pads(&[12]);
    slow.platter = at(RPM_33F * 0.75, true);
    a.tick(&slow);
    run(&mut p, 30, 512);
    let f2 = a.host.scope[S_SUBHZ].get();
    assert!((f2 / f1 - 0.75).abs() < 0.01, "the tape at 3/4 speed: {f1} -> {f2}");
    // a full stop is silent (a tape stop), Platter FREE leaves the pitch alone
    slow.platter = at(0.0, true);
    a.tick(&slow);
    let (l, _) = run(&mut p, 40, 512);
    assert!(peak(&l[l.len() - 4096..]) < 0.02, "a stopped tape is silent: {}", peak(&l[l.len() - 4096..]));
    set(&a, PLATTER, 0.0);
    a.tick(&slow);
    run(&mut p, 40, 512);
    assert!((a.host.scope[S_SUBHZ].get() - f1).abs() < 0.1, "FREE: the platter does not touch the pitch");
}

#[test]
fn the_score_plays_a_progression_by_itself_from_one_held_pad() {
    let mut a = app();
    set(&a, SCORE, 1.0);
    set(&a, STEP, 1.0);
    set(&a, CHORD, 0.0);
    set(&a, PROG, 0.0); // i VI III VII, two steps each
    let mut p = a.audio_processor().unwrap();
    a.tick(&pads(&[12]));
    let mut roots = Vec::new();
    for _ in 0..8 {
        run(&mut p, 94, 512); // just over a second: one step
        roots.push(a.host.scope[S_SUBHZ].get());
    }
    let semis: Vec<i32> = roots.iter().map(|f| (12.0 * (f / roots[0]).log2()).round() as i32).collect();
    // after step k the score is on step k + 1: VI VI III III VII VII i i (C major's relative: 8, 8, 3, 3, 10, 10, 0)
    assert_eq!(semis, vec![0, 8, 8, 3, 3, 10, 10, 0], "the progression from E: {roots:?}");
    assert!(a.host.scope[S_STEP].get() >= 0.0);
    a.tick(&Input::default());
    run(&mut p, 5, 512);
    assert_eq!(a.host.scope[S_STEP].get(), -1.0, "let go, the score stops");
}

#[test]
fn a_stick_click_rises_into_a_hit() {
    let mut a = app();
    set(&a, RISE_LEN, 1.0);
    set(&a, SIZE, 0.0);
    let mut p = a.audio_processor().unwrap();
    a.tick(&Input { stick_click: true, ..Default::default() });
    a.tick(&Input::default());
    let (l, _) = run(&mut p, 40, 512); // 0.43 s into a 0.5 s riser
    assert!(a.host.scope[S_RISER].get() > 0.5, "the riser runs");
    assert_eq!(a.host.scope[S_VOICES].get(), 0.0, "no note yet");
    let early = rms(&l[..4096]);
    let late = rms(&l[l.len() - 4096..]);
    assert!(late > early * 4.0, "it swells: {early} -> {late}");
    run(&mut p, 20, 512);
    assert_eq!(a.host.scope[S_VOICES].get(), 1.0, "and lands on a hit");
}

#[test]
fn every_setting_is_on_the_slide_and_the_bank_file_is_the_presets() {
    let mut seen = [false; COUNT];
    for m in slide::SPEC.macros {
        seen[m] = true;
    }
    for p in slide::SPEC.pages {
        for c in p.ctrls {
            assert!(!seen[*c] || !slide::SPEC.macros.contains(c), "{} is on two screens", DEFS[*c].label);
            seen[*c] = true;
        }
    }
    let missing: Vec<&str> = (0..COUNT).filter(|i| !seen[*i]).map(|i| DEFS[i].label).collect();
    assert!(missing.is_empty(), "not on the slide: {missing:?}");
    assert!(presets::ALL.len() >= 10);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/presets/leviathan.json");
    let want = presets::bank_json();
    if std::env::var("LEVIATHAN_WRITE_BANK").is_ok() {
        std::fs::write(&path, &want).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap_or_default(), want, "assets/presets/leviathan.json is stale (LEVIATHAN_WRITE_BANK=1)");
    // every preset is a whole sound, and different from the defaults
    for p in presets::ALL.iter() {
        assert!(p.vals.iter().enumerate().all(|(k, (i, v))| k == *i && (0.0..=1.0).contains(v)), "{}", p.name);
        assert!(p.vals.iter().any(|(i, v)| (v - default_norm(*i)).abs() > 0.01), "{} changes something", p.name);
    }
}

#[test]
fn the_slide_does_what_every_slide_does() {
    let mut a = LeviathanApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    let dir = std::env::temp_dir().join(format!("leviathan-slide-{}", std::process::id()));
    a.set_slide_dir(dir.clone());
    crate::ui_kit::slide_kit::conformance::run(&mut a as &mut dyn App, &slide::SPEC, &dir);
}

#[test]
fn a_double_tap_puts_a_setting_back_to_its_default_and_the_app_claims_the_platter() {
    use crate::ui_kit::slide_kit::{slider_x, BAR_W, BAR_X, NAMES_HIT, SL_Y0};
    let mut a = LeviathanApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    a.set_slide_dir(std::env::temp_dir().join(format!("leviathan-tap-{}", std::process::id())));
    assert_eq!(a.platter().unwrap().rpm, RPM_33F, "TAPE: the motor turns the platter at 33 1/3");
    for (page, pg) in slide::PAGES.iter().enumerate() {
        let sw = BAR_W / slide::SPEC.count() as f32;
        a.slint_pointer_wide(BAR_X + (page as f32 + 1.5) * sw, NAMES_HIT as f32 + 8.0, 0.0);
        a.slint_pointer_wide(-1.0, -1.0, 0.0);
        for _ in 0..90 {
            a.tick(&Input::default());
        }
        for (k, c) in pg.ctrls.iter().enumerate() {
            a.host.params.set_norm(*c, if default_norm(*c) > 0.5 { 0.0 } else { 1.0 });
            assert_ne!(a.host.params.get(*c), DEFS[*c].default);
            let x = slider_x(pg.ctrls.len(), k);
            for _ in 0..2 {
                a.slint_pointer_wide(x, SL_Y0 as f32 + 60.0, 0.0);
                a.slint_pointer_wide(-1.0, -1.0, 0.0);
            }
            assert!((a.host.params.get(*c) - DEFS[*c].default).abs() < 1.0e-4, "{}: double tap resets it", DEFS[*c].label);
            std::thread::sleep(std::time::Duration::from_millis(420));
        }
    }
}

/// Release timing on this machine: the heaviest realistic load (six voices, 16 saws each, every layer on).
#[test]
fn cpu_time_per_block() {
    let mut a = app();
    for i in [SIZE, VOICES, GRIT, AIR, REVERB, params::WIDTH] {
        a.host.params.set_norm(i, 1.0);
    }
    let mut p = a.audio_processor().unwrap();
    a.tick(&pads(&[12, 13, 14, 15, 8, 9]));
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..20 {
        p.process(&mut buf, 2, 48_000.0);
    }
    let mut times = Vec::new();
    for _ in 0..400 {
        let t = std::time::Instant::now();
        p.process(&mut buf, 2, 48_000.0);
        times.push(t.elapsed().as_secs_f64() * 1e6);
    }
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let worst = times.iter().cloned().fold(0.0, f64::max);
    eprintln!("LEVIATHAN CPU: mean {mean:.0} us, worst {worst:.0} us per 512-frame block (budget 10667 us)");
    assert!(mean < 10_667.0 * 0.5, "mean {mean} us");
}
