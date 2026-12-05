//! What Tectonic must do, proved on rendered audio: pads sound and stop, the sound really evolves, the lows stay
//! mono, the output is clean and below full scale, and the audio thread is deterministic and allocation-free.

use super::*;
use crate::app::App;
use crate::apps::studio::tests::alloc_guard;
use crate::audio::AudioProcessor;

const SR: f32 = 48_000.0;

pub fn app() -> TectonicApp {
    TectonicApp::new(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
}

fn pad(i: usize) -> Input {
    let mut inp = Input::default();
    inp.grid[i] = true;
    inp.pad_pressure[i] = 0.5;
    inp
}

/// Renders `secs` of stereo in blocks of `block` frames.
fn render(p: &mut Box<dyn AudioProcessor>, secs: f32, block: usize) -> Vec<f32> {
    let frames = (secs * SR) as usize;
    let mut out = Vec::with_capacity(frames * 2);
    let mut buf = vec![0.0f32; block * 2];
    let mut done = 0;
    while done < frames {
        let n = block.min(frames - done);
        p.process(&mut buf[..n * 2], 2, SR);
        out.extend_from_slice(&buf[..n * 2]);
        done += n;
    }
    out
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn left(x: &[f32]) -> Vec<f32> {
    x.chunks(2).map(|f| f[0]).collect()
}

/// Spectral centroid (Hz) of `x` by a direct DFT over 2048 samples, 1..400 bins (up to ~9.4 kHz).
fn centroid(x: &[f32]) -> f32 {
    let n = 2048.min(x.len());
    let (mut num, mut den) = (0.0f64, 0.0f64);
    for k in 1..400 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x[..n].iter().enumerate() {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
            let a = std::f64::consts::TAU * k as f64 * i as f64 / n as f64;
            re += *v as f64 * w * a.cos();
            im -= *v as f64 * w * a.sin();
        }
        let m = (re * re + im * im).sqrt();
        num += m * k as f64 * SR as f64 / n as f64;
        den += m;
    }
    (num / den.max(1e-12)) as f32
}

#[test]
fn a_held_pad_plays_and_a_released_one_goes_quiet() {
    let mut a = app();
    let mut p = a.audio_processor().unwrap();
    assert!(rms(&render(&mut p, 0.2, 512)) < 1e-6, "silent before a pad");
    a.tick(&pad(12));
    let held = render(&mut p, 0.5, 512);
    assert!(rms(&held[held.len() / 2..]) > 0.02, "a held pad sounds: rms {}", rms(&held));
    a.tick(&Input::default());
    let _ = render(&mut p, 2.0, 512);
    let after = render(&mut p, 0.2, 512);
    assert!(rms(&after) < 1e-4, "released, it goes quiet: rms {}", rms(&after));
}

#[test]
fn pads_are_a_scale_from_the_bottom_left() {
    let mut a = app();
    crate::song_key::set(crate::song_key::Key { on: false, tonic: 0, minor: false });
    let mut p = a.audio_processor().unwrap();
    // bottom-left (pad 12) is the root, A1 = 55 Hz; the next pad up the scale (13) is a minor third above
    for (pad_i, hz) in [(12usize, 55.0f32), (13, 55.0 * 2f32.powf(3.0 / 12.0))] {
        a.tick(&pad(pad_i));
        let _ = render(&mut p, 0.5, 512);
        assert!((a.scope(S_NOTE) - (69.0 + 12.0 * (hz / 440.0).log2())).abs() < 0.05, "pad {pad_i}: note {}", a.scope(S_NOTE));
        a.tick(&Input::default());
        let _ = render(&mut p, 1.0, 512);
    }
}

#[test]
fn a_held_note_evolves_over_a_minute() {
    let mut a = app();
    a.params().set(P_PRESSURE, 0.0); // no quakes: the movement is the plates' alone
    let mut p = a.audio_processor().unwrap();
    a.tick(&pad(12));
    let mut cents = Vec::new();
    let mut cuts = Vec::new();
    for _ in 0..12 {
        let x = render(&mut p, 5.0, 512);
        let l = left(&x);
        cents.push(centroid(&l[l.len() - 2048..]));
        cuts.push(a.scope(S_CUT));
    }
    let (lo, hi) = cents.iter().fold((f32::MAX, 0.0f32), |(a, b), c| (a.min(*c), b.max(*c)));
    let (clo, chi) = cuts.iter().fold((f32::MAX, 0.0f32), |(a, b), c| (a.min(*c), b.max(*c)));
    eprintln!("centroids over a minute: {cents:.0?}\ncutoffs: {cuts:.0?}");
    assert!(hi > lo * 1.3, "the spectral centroid moves by more than 30 %: {lo}..{hi}");
    assert!(chi > clo * 1.5, "the cutoff moves by more than half: {clo}..{chi}");
    // and with Drift at zero it stands still
    let mut b = app();
    b.params().set(P_PRESSURE, 0.0);
    b.params().set(P_DRIFT, 0.0);
    let mut q = b.audio_processor().unwrap();
    b.tick(&pad(12));
    let mut still = Vec::new();
    for _ in 0..4 {
        let _ = render(&mut q, 5.0, 512);
        still.push(b.scope(S_CUT));
    }
    assert!(still.iter().all(|c| (c - still[0]).abs() < 0.5), "no drift, no movement: {still:?}");
}

/// The amplitude of `x` at exactly `hz` (a Goertzel-style single-bin DFT over a whole number of cycles).
fn at_hz(x: &[f32], hz: f32) -> f32 {
    let cycles = ((x.len() as f32 * hz / SR).floor()).max(1.0);
    let n = (cycles * SR / hz) as usize;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, v) in x[x.len() - n..].iter().enumerate() {
        let a = std::f64::consts::TAU * hz as f64 * i as f64 / SR as f64;
        re += *v as f64 * a.cos();
        im += *v as f64 * a.sin();
    }
    (2.0 * (re * re + im * im).sqrt() / n as f64) as f32
}

#[test]
fn the_lows_are_mono_and_the_highs_are_wide() {
    let mut a = app();
    a.params().set(P_WIDTH, 100.0);
    a.params().set(P_DETUNE, 40.0);
    a.params().set(P_BLEND, 100.0);
    a.params().set(P_CUTOFF, 70.0);
    let mut p = a.audio_processor().unwrap();
    a.tick(&pad(12));
    let x = render(&mut p, 3.0, 512);
    let mid: Vec<f32> = x.chunks(2).map(|f| 0.5 * (f[0] + f[1])).collect();
    let side: Vec<f32> = x.chunks(2).map(|f| 0.5 * (f[0] - f[1])).collect();
    // the note is A1, 55 Hz, an octave under the 120 Hz crossover; its fifth harmonic (275 Hz) is above it
    let (ml, sl) = (at_hz(&mid[SR as usize..], 55.0), at_hz(&side[SR as usize..], 55.0));
    let (mh, sh) = (at_hz(&mid[SR as usize..], 275.0), at_hz(&side[SR as usize..], 275.0));
    eprintln!("55 Hz: mid {ml}, side {sl} ({:.1} dB); 275 Hz: mid {mh}, side {sh} ({:.1} dB)", 20.0 * (sl / ml).log10(), 20.0 * (sh / mh).log10());
    assert!(sl < ml * 0.01, "below the crossover the side is 40 dB under the mid: mid {ml}, side {sl}");
    let _ = (mh, sh);
    eprintln!("side / mid overall: {:.1} dB", 20.0 * (rms(&side) / rms(&mid)).log10());
    assert!(rms(&side) > 0.05 * rms(&mid), "above the crossover there is width: side {} mid {}", rms(&side), rms(&mid));
}

#[test]
fn every_preset_is_finite_below_full_scale_and_has_no_dc() {
    for i in 0..N_PRESETS {
        let mut a = app();
        a.load_preset(i);
        a.running.store(true, Relaxed);
        let mut p = a.audio_processor().unwrap();
        a.tick(&pad(13));
        let x = render(&mut p, 4.0, 512);
        a.quake();
        a.tick(&pad(13));
        let y = render(&mut p, 2.0, 512);
        let all: Vec<f32> = x.iter().chain(y.iter()).copied().collect();
        assert!(all.iter().all(|v| v.is_finite()), "{}: finite", PRESETS[i].0);
        let peak = all.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak < 1.0, "{}: peak {peak}", PRESETS[i].0);
        assert!(rms(&all) > 0.01, "{}: audible ({})", PRESETS[i].0, rms(&all));
        let l = left(&all);
        let mean = l.iter().sum::<f32>() / l.len() as f32;
        assert!(mean.abs() < 0.01, "{}: DC {mean}", PRESETS[i].0);
    }
    assert!(N_PRESETS >= 8);
}

#[test]
fn the_first_preset_is_the_defaults_and_a_preset_step_loads_a_sound() {
    let mut a = app();
    a.load_preset(0);
    for k in 0..NP {
        assert_eq!(a.params().get(k), DEFS[k].default, "{}", DEFS[k].label);
    }
    a.params().set(P_PRESET, 2.0);
    a.tick(&Input::default());
    assert_eq!(a.params().get(P_DRIVE), 70.0, "Magma's drive");
    // a double-tap (reset) on a row puts back the default
    a.params().set(P_CUTOFF, 90.0);
    assert!(a.reset_row(P_CUTOFF));
    assert_eq!(a.params().get(P_CUTOFF), DEFS[P_CUTOFF].default);
}

#[test]
fn pressure_builds_tension_and_a_quake_releases_it() {
    let mut a = app();
    a.params().set(P_PRESSURE, 100.0);
    a.params().set(P_FAULT, 0.0);
    let mut p = a.audio_processor().unwrap();
    a.tick(&pad(12));
    let _ = render(&mut p, 10.0, 512);
    let t = a.scope(S_TENSION);
    assert!(t > 0.4 && t < 0.6, "full pressure fills half the tension in ten seconds: {t}");
    let before = a.scope(S_CUT);
    a.quake();
    let _ = render(&mut p, 0.05, 512);
    assert!(a.scope(S_TENSION) < 0.01, "a quake lets the tension go");
    assert!(a.scope(S_QUAKE) > 0.5 && a.scope(S_CUT) > before * 2.0, "and opens the filter: {} -> {}", before, a.scope(S_CUT));
    let _ = render(&mut p, 6.0, 512);
    assert!(a.scope(S_QUAKE) < 0.05, "the quake decays");
    // Fault on Auto quakes by itself when the tension is full
    a.params().set(P_FAULT, 1.0);
    let _ = render(&mut p, 21.0, 512);
    assert!(a.scope(S_TENSION) < 0.99, "auto fault released it: {}", a.scope(S_TENSION));
}

#[test]
fn the_pattern_plays_on_its_own_and_stops() {
    let mut a = app();
    a.params().set(P_MODE, 2.0);
    let mut p = a.audio_processor().unwrap();
    assert!(rms(&render(&mut p, 1.0, 512)) < 1e-6, "not running: silent");
    a.toggle_running();
    let x = render(&mut p, 4.0, 512);
    // gates open and close: the level in 20 ms windows rises and falls
    let l = left(&x);
    let w: Vec<f32> = l.chunks(960).map(rms).collect();
    let loud = w.iter().filter(|v| **v > 0.02).count();
    let quiet = w.iter().filter(|v| **v < 0.005).count();
    assert!(loud > 20 && quiet > 5, "it pulses: {loud} loud windows, {quiet} quiet");
    assert!(a.scope(S_STEP) >= 0.0);
    a.toggle_running();
    let _ = render(&mut p, 2.0, 512);
    assert!(rms(&render(&mut p, 0.5, 512)) < 1e-4, "stopped: quiet");
}

#[test]
fn the_drone_and_the_arpeggio() {
    let mut a = app();
    a.params().set(P_MODE, 1.0);
    let mut p = a.audio_processor().unwrap();
    a.toggle_running();
    assert!(rms(&render(&mut p, 1.0, 512)) > 0.02, "the drone sounds with no key held");
    let mut b = app();
    b.params().set(P_MODE, 3.0);
    b.params().set(P_DENSITY, 100.0);
    let mut q = b.audio_processor().unwrap();
    b.toggle_running();
    assert!(rms(&render(&mut q, 0.5, 512)) < 1e-6, "an arpeggio of nothing is silent");
    let mut two = pad(12);
    two.grid[14] = true;
    b.tick(&two);
    let mut notes = std::collections::BTreeSet::new();
    for _ in 0..40 {
        let _ = render(&mut q, 0.05, 512);
        let n = b.scope(S_NOTE);
        if n > 0.0 {
            notes.insert((n * 10.0).round() as i32);
        }
    }
    assert!(notes.len() >= 2, "it walks the held keys: {notes:?}");
}

#[test]
fn the_same_seed_gives_the_same_sound_in_any_block_size() {
    let run = |block: usize, seed: f32| {
        let mut a = app();
        a.params().set(P_SEED, seed);
        let mut p = a.audio_processor().unwrap();
        a.tick(&pad(12));
        render(&mut p, 3.0, block)
    };
    let a = run(512, 3.0);
    let b = run(512, 3.0);
    assert_eq!(a, b, "deterministic");
    let c = run(97, 3.0);
    let worst = a.iter().zip(c.iter()).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
    assert!(worst < 1e-4, "block-size invariant: worst difference {worst}");
    assert_ne!(a, run(512, 4.0), "another seed moves differently");
}

#[test]
fn the_platter_on_home_scrubs_the_evolution_clock() {
    let mut a = app();
    let mut p = a.audio_processor().unwrap();
    a.tick(&pad(12));
    let _ = render(&mut p, 1.0, 512);
    let t0 = a.scope(S_TIME);
    let mut inp = pad(12);
    inp.platter.present = true;
    inp.platter.angle = 0.0;
    a.tick(&inp);
    inp.platter.angle = std::f64::consts::TAU * 2.0; // two turns: a minute forward
    a.tick(&inp);
    let _ = render(&mut p, 0.02, 512);
    let t1 = a.scope(S_TIME);
    assert!((t1 - t0 - 60.0).abs() < 1.0, "two turns are a minute: {t0} -> {t1}");
    inp.platter.angle = 0.0;
    a.tick(&inp);
    let _ = render(&mut p, 0.02, 512);
    assert!((a.scope(S_TIME) - t0).abs() < 1.0, "and back");
}

#[test]
fn the_audio_thread_allocates_nothing() {
    let mut a = app();
    a.params().set(P_VOICES, 3.0);
    a.params().set(P_GROWL, 50.0);
    let mut p = a.audio_processor().unwrap();
    let mut keys = pad(12);
    keys.grid[13] = true;
    keys.grid[15] = true;
    a.tick(&keys);
    let mut buf = vec![0.0f32; 1024];
    let mut calls = 0;
    for blk in 0..400 {
        if blk == 200 {
            a.params().set(P_MODE, 2.0);
            a.toggle_running();
            a.quake();
        }
        let (_, n) = alloc_guard::count(|| p.process(&mut buf, 2, SR));
        if blk > 2 {
            calls += n;
        }
    }
    assert_eq!(calls, 0, "the processor called the allocator {calls} times");
}

#[test]
fn cpu_per_block() {
    let mut a = app();
    a.params().set(P_VOICES, 3.0);
    a.params().set(P_GROWL, 50.0);
    let mut p = a.audio_processor().unwrap();
    let mut keys = pad(12);
    keys.grid[13] = true;
    keys.grid[15] = true;
    a.tick(&keys);
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..50 {
        p.process(&mut buf, 2, SR);
    }
    let mut times = Vec::new();
    for _ in 0..1000 {
        let t = std::time::Instant::now();
        p.process(&mut buf, 2, SR);
        times.push(t.elapsed().as_secs_f64() * 1e6);
    }
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let worst = times.iter().cloned().fold(0.0, f64::max);
    eprintln!("TECTONIC CPU: 512 frames at 48 kHz, three voices + growl: mean {mean:.1} us, worst {worst:.1} us (budget 10667 us)");
    assert!(mean < 2000.0, "mean {mean} us");
}

#[test]
fn the_mod_inputs_are_on_the_bus() {
    let bus = Arc::new(ModBus::new());
    let _a = TectonicApp::new(Arc::new(Clock::new()), Arc::clone(&bus), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    let names = bus.names();
    for n in ["Tectonic: Pressure", "Tectonic: Drift", "Tectonic: Cutoff", "Tectonic: Drive", "Tectonic: Weight", "Tectonic: Quake"] {
        assert!(names.iter().any(|x| x == n), "{n} registered");
    }
}

#[test]
fn slide_pictures() {
    // SLIDE_PICS=<dir> writes every screen, playing, in both looks (see the conformance run in slide.rs)
    let Ok(out) = std::env::var("SLIDE_PICS") else { return };
    let mut a = app();
    let dir = std::env::temp_dir().join(format!("tectonic-pics-{}", std::process::id()));
    a.set_slide_dir(dir);
    let mut p = a.audio_processor().unwrap();
    a.params().set(P_MODE, 2.0);
    a.toggle_running();
    for _ in 0..400 {
        a.tick(&pad(12));
        let _ = render(&mut p, 1.0 / 30.0, 512);
    }
    let _ = std::fs::create_dir_all(&out);
    for dark in [true, false] {
        if let Some(s) = a.slide_mut() {
            s.dark = dark;
        }
        for sc in 0..slide::SPEC.count() {
            if let Some(s) = a.slide_mut() {
                s.snap(sc);
            }
            let px = a.paint_window(0, 800, 432);
            let f = std::fs::File::create(format!("{out}/tectonic-{sc}-{}.png", if dark { "dark" } else { "light" })).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&px).unwrap();
        }
    }
}

#[test]
fn the_quake_input_and_pad_pressure_move_the_sound() {
    let mut a = app();
    a.params().set(P_FAULT, 0.0);
    let mut p = a.audio_processor().unwrap();
    a.tick(&pad(12));
    let _ = render(&mut p, 1.0, 512);
    let soft_cut = a.scope(S_CUT);
    // a firmer press opens the filter (Touch 50 %)
    let mut firm = pad(12);
    firm.pad_pressure[12] = 1.0;
    a.tick(&firm);
    let _ = render(&mut p, 0.05, 512);
    assert!(a.scope(S_CUT) > soft_cut * 1.5, "pressure opens it: {soft_cut} -> {}", a.scope(S_CUT));
    // a rising edge on "Tectonic: Quake" is a quake; holding it high is not a second one
    a.quake_in.set(1.0);
    let _ = render(&mut p, 0.05, 512);
    assert!(a.scope(S_QUAKE) > 0.3, "the input quakes");
    let _ = render(&mut p, 6.0, 512);
    assert!(a.scope(S_QUAKE) < 0.05, "held high, no second quake");
}
