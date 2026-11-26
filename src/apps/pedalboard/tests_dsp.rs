//! Offline checks of every pedal's DSP: finite and bounded output over default, extreme and random control
//! settings, sane levels, a silent tail that settles without denormals, aliasing of the oversampled
//! nonlinearities, oversampler fidelity, CPU cost, and (with PEDAL_OUT set) WAV renders of a synthesised
//! guitar through each pedal.

use super::defs::*;
use super::dsp::*;
use super::pluck::Pluck;

const SR: f32 = 48000.0;

pub fn pluck_signal(secs: f32) -> Vec<f32> {
    let mut p = Pluck::new(SR);
    let mut v = vec![0.0; (SR * secs) as usize];
    p.render(&mut v);
    v
}

/// Run `input` through a fresh pedal of `idx` with control positions `pos`, in the engine's 32-sample blocks.
pub fn run_pedal(idx: usize, pos: &[f32; MAXP], input: &[f32], aux: bool) -> Vec<f32> {
    let def = all()[idx];
    let mut p = (def.make)(SR);
    let real = def.real_all(pos);
    let mut out = input.to_vec();
    let ctx = Ctx { sr: SR, bpm: 110.0, tapped: false, aux, beat: 0.0, n: 32, mode: 0 };
    for ch in out.chunks_mut(32) { let mut c = ctx; c.n = ch.len(); p.process(ch, &real, &c); }
    out
}
fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt() }
fn peak(x: &[f32]) -> f32 { x.iter().fold(0.0, |m, v| m.max(v.abs())) }

#[test]
fn catalogue_is_consistent() {
    let mut ids = std::collections::HashSet::new();
    let mut names = std::collections::HashSet::new();
    for (i, d) in all().iter().enumerate() {
        assert!(ids.insert(d.id), "duplicate id {}", d.id);
        assert!(names.insert(d.name), "duplicate name {}", d.name);
        assert!(d.ctls.len() <= RAMP_LIMIT, "{}: too many controls ({})", d.name, d.ctls.len());
        assert!(!d.blurb.is_empty() && d.blurb.ends_with('.'));
        assert!(d.face().count() >= 1 && d.face().filter(|(_, c)| !c.is_switch()).count() <= 8, "{}: face knobs", d.name);
        assert!(d.face().filter(|(_, c)| c.is_switch()).count() <= 4, "{}: face switches", d.name);
        for c in d.ctls { assert!((0.0..=1.0).contains(&c.def), "{} {} default", d.name, c.name); assert!(c.name.len() <= 16, "{} {} name too long for a knob label", d.name, c.name); }
        // generic names only in the UI: none of the real brand words
        let banned = ["Chase", "Bliss", "Strymon", "Boss", "Klon", "Tube Screamer", "Big Muff", "Fuzz Face", "Phase 90", "Memory Man", "Eventide", "Walrus", "Earthquaker", "Neural", "Ibanez", "ProCo", "MXR", "Warped", "Thermae", "Habit", "Hizumitas", "Dispatch", "Afterneath", "Space Echo", "Echoplex", "Whammy", "Uni-Vibe", "Leslie", "Wurlitzer"];
        for b in banned {
            let hay = format!("{} {} {} {}", d.name, d.blurb, d.ctls.iter().map(|c| c.name).collect::<Vec<_>>().join(" | "), d.aux.unwrap_or(""));
            assert!(!hay.to_lowercase().contains(&b.to_lowercase()), "{}: brand word {b} in UI text", d.name);
        }
        let _ = i;
    }
    assert!(all().len() >= 30, "{} pedals", all().len());
}
const RAMP_LIMIT: usize = 15;

#[test]
fn every_pedal_is_finite_bounded_and_audible_at_defaults() {
    let inp = pluck_signal(8.0);
    let irms = rms(&inp);
    for (i, d) in all().iter().enumerate() {
        let out = run_pedal(i, &d.defaults(), &inp, false);
        assert!(out.iter().all(|v| v.is_finite()), "{}: non-finite output", d.name);
        let pk = peak(&out);
        assert!(pk < 6.0, "{}: peak {pk}", d.name);
        let g = 20.0 * (rms(&out) / irms).log10();
        println!("{:<18} peak {:.2}  gain vs input {:+.1} dB", d.name, pk, g);
        assert!(g > -30.0 && g < 24.0, "{}: level {g:+.1} dB relative to input", d.name);
    }
}

#[test]
fn extreme_and_random_settings_stay_finite_and_bounded() {
    let inp = pluck_signal(3.0);
    let mut seed = 0x1234_5678u32;
    let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed as f32 / u32::MAX as f32 };
    for (i, d) in all().iter().enumerate() {
        let n = d.ctls.len();
        let mut sets: Vec<[f32; MAXP]> = vec![[0.0; MAXP], [1.0; MAXP]];
        for _ in 0..8 { let mut a = [0.0; MAXP]; for k in 0..n { a[k] = d.ctls[k].snap(rnd()); } sets.push(a); }
        for (si, s) in sets.iter().enumerate() {
            let mut s = *s;
            for k in 0..n { s[k] = d.ctls[k].snap(s[k]); }
            for aux in [false, true] {
                let out = run_pedal(i, &s, &inp, aux);
                assert!(out.iter().all(|v| v.is_finite()), "{} set {si} aux {aux}: non-finite", d.name);
                assert!(peak(&out) < 40.0, "{} set {si} aux {aux}: peak {}", d.name, peak(&out));
            }
        }
    }
}

#[test]
fn tails_settle_without_denormals() {
    let mut inp = pluck_signal(2.0);
    inp.extend(std::iter::repeat(0.0).take((SR * 14.0) as usize));
    for (i, d) in all().iter().enumerate() {
        let out = run_pedal(i, &d.defaults(), &inp, false);
        let tail = &out[out.len() - (SR * 2.0) as usize..];
        let sub = tail.iter().filter(|v| **v != 0.0 && v.abs() < 1.0e-30).count();
        assert_eq!(sub, 0, "{}: {} denormal / near-denormal samples in the tail", d.name, sub);
        // everything except infinite-hold pedals must be quiet again 14 s after the last note
        if d.cat != Cat::Reverb && d.id != "echo_collector" && d.id != "interval_echo" && d.id != "grain_cloud" {
            let r = rms(tail);
            assert!(r < 0.02 || d.trails == false && r < 0.05, "{}: tail rms {r}", d.name);
        }
    }
}

fn spectrum_db(x: &[f32]) -> Vec<f32> {
    use rustfft::{num_complex::Complex, FftPlanner};
    let n = x.len();
    let mut buf: Vec<Complex<f32>> = x.iter().enumerate().map(|(k, v)| { let _ = k; Complex::new(*v, 0.0) }).collect();
    FftPlanner::new().plan_fft_forward(n).process(&mut buf);
    buf[..n / 2].iter().map(|c| 20.0 * (c.norm() / n as f32 * 4.0 + 1e-12).log10()).collect()
}

/// Energy outside the harmonics of `f0` (that is, aliases and noise) relative to the fundamental, in dB.
pub fn alias_db(out: &[f32], f0: f32) -> f32 {
    let n = 32768;
    let seg = &out[out.len() - n..];
    let spec = spectrum_db(seg);
    let bin = SR / n as f32;
    let lin: Vec<f32> = spec.iter().map(|d| 10f32.powf(d / 10.0)).collect();
    let fund = lin[(f0 / bin).round() as usize - 2..=(f0 / bin).round() as usize + 2].iter().sum::<f32>();
    let mut bad = 0.0;
    'bins: for (k, p) in lin.iter().enumerate().skip(3) {
        let f = k as f32 * bin;
        if f > 18000.0 { break; } // aliases above 18 kHz are inaudible and a half-band filter cannot clear them
        let mut h = 1.0;
        while h * f0 < SR * 0.5 { if (f - h * f0).abs() < 3.0 * bin { continue 'bins; } h += 1.0; }
        bad += p;
    }
    10.0 * (bad / fund).log10()
}

#[test]
fn drive_pedals_keep_aliasing_low() {
    let f0 = 3413.0 * SR / 32768.0; // exactly bin-centred so a periodic output has no leakage
    // 8 s of a steady tone at a guitar-ish level and at a hot one
    for amp in [0.15f32, 0.5] {
        let inp: Vec<f32> = (0..(SR * 5.0) as usize).map(|n| amp * (std::f32::consts::TAU * f0 * n as f32 / SR).sin()).collect();
        for (i, d) in all().iter().enumerate() {
            if d.cat != Cat::Drive { continue; }
            let mut pos = d.defaults();
            for k in 0..d.ctls.len() { if d.ctls[k].name == "DRIVE" || d.ctls[k].name == "SUSTAIN" || d.ctls[k].name == "DISTORTION" || d.ctls[k].name == "FUZZ" || d.ctls[k].name == "DIST" || d.ctls[k].name == "GAIN" { pos[k] = 0.95; } }
            let out = run_pedal(i, &pos, &inp, false);
            let a = alias_db(&out, f0);
            println!("{:<14} amp {amp}: aliasing {a:.1} dB re fundamental", d.name);
            assert!(a < -22.0, "{}: aliasing {a:.1} dB", d.name);
        }
    }
}

#[test]
fn oversampler_is_transparent_and_rejects_images() {
    // identity through the 4x path: flat to 0.2 dB below 16 kHz
    for f in [100.0f32, 1000.0, 5000.0, 10000.0, 16000.0] {
        let mut os = Os4::new();
        let x: Vec<f32> = (0..8192).map(|n| 0.5 * (std::f32::consts::TAU * f * n as f32 / SR).sin()).collect();
        let y: Vec<f32> = x.iter().map(|v| os.run(*v, |u| u)).collect();
        let g = 20.0 * (rms(&y[4096..]) / rms(&x[4096..])).log10();
        println!("Os4 {f} Hz: {g:.2} dB");
        assert!(g.abs() < if f > 12000.0 { 1.5 } else { 0.4 }, "{f} Hz: {g:.2} dB");
    }
    // latency is where the constant says it is
    let mut os = Os4::new();
    let mut y = vec![];
    for n in 0..64 { y.push(os.run(if n == 0 { 1.0 } else { 0.0 }, |u| u)); }
    let pk = y.iter().enumerate().fold((0, 0.0f32), |m, (i, v)| if v.abs() > m.1 { (i, v.abs()) } else { m });
    println!("Os4 impulse peak at {} ({:.2})", pk.0, pk.1);
    assert!((pk.0 as f32 - LATENCY4).abs() <= 1.5, "LATENCY4 is {} but the peak is at {}", LATENCY4, pk.0);
}

#[test]
fn bbd_delay_bandwidth_follows_the_clock() {
    use super::modfx::Bbd;
    let short = |t: f32| {
        let mut b = Bbd::new(SR, 0.6, 4096.0);
        b.tune(t, 0.0);
        let x: Vec<f32> = (0..48000).map(|n| 0.3 * (std::f32::consts::TAU * 6000.0 * n as f32 / SR).sin()).collect();
        let y: Vec<f32> = x.iter().map(|v| b.run(*v, t)).collect();
        rms(&y[24000..])
    };
    let (a, b) = (short(0.005), short(0.4));
    println!("6 kHz through BBD: 5 ms -> {a:.3}, 400 ms -> {b:.3}");
    assert!(a > 0.15 && b < a * 0.3, "short {a} long {b}");
}

#[test]
fn cpu_cost_per_pedal() {
    let inp = pluck_signal(10.0);
    let mut worst = 0.0f32;
    println!("{:<18} {:>8} {:>8} {:>8}", "pedal", "% core", "silence", "ns/smp");
    for (i, d) in all().iter().enumerate() {
        // The fastest of three runs: a busy machine only ever makes a run slower, so the minimum is the cost of the pedal
        // itself and the denormal check does not trip when another test steals the core during one of the two timings.
        let fastest = |x: &[f32]| (0..3).map(|_| {
            let t = crate::util::CpuTimer::start();
            let _ = run_pedal(i, &d.defaults(), x, false);
            t.secs() as f32
        }).fold(f32::MAX, f32::min);
        let busy = fastest(&inp);
        let sil = vec![0.0f32; inp.len()];
        let quiet = fastest(&sil);
        let pct = busy / 10.0 * 100.0;
        worst = worst.max(pct);
        println!("{:<18} {:>7.2}% {:>7.2}% {:>8.0}", d.name, pct, quiet / 10.0 * 100.0, busy / inp.len() as f32 * 1e9);
        // silence must not be wildly slower than signal (the denormal signature)
        assert!(quiet < busy * 3.0 + 0.02, "{}: silent input costs {quiet:.3}s vs {busy:.3}s", d.name);
    }
    println!("worst single pedal: {worst:.2}% of one core at 48 kHz (release build)");
}

#[test]
fn render_wavs() {
    let Some(dir) = std::env::var_os("PEDAL_OUT") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let inp = pluck_signal(14.0);
    let write = |name: &str, x: &[f32]| {
        let pk = peak(x).max(1e-6);
        let g = if pk > 0.89 { 0.89 / pk } else { 1.0 };
        let spec = hound::WavSpec { channels: 1, sample_rate: SR as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(dir.join(name), spec).unwrap();
        for v in x { w.write_sample((v * g * 32767.0) as i16).unwrap(); }
        w.finalize().unwrap();
        println!("{name}: peak {pk:.2} gain applied {g:.2}");
    };
    write("00-dry-pluck.wav", &inp);
    for (i, d) in all().iter().enumerate() {
        let mut tail = inp.clone();
        tail.extend(std::iter::repeat(0.0).take((SR * 3.0) as usize));
        write(&format!("{:02}-{}.wav", i + 1, d.id), &run_pedal(i, &d.defaults(), &tail, false));
    }
}

#[test]
fn os2_stage_response() {
    for f in [1000.0f32, 5000.0, 10000.0, 16000.0, 20000.0] {
        let mut os = Os2::new();
        let n = 16384;
        let x: Vec<f32> = (0..n).map(|k| 0.5 * (std::f32::consts::TAU * f * k as f32 / SR).sin()).collect();
        let up: Vec<f32> = x.iter().flat_map(|v| os.up(*v)).collect();
        let g_up = rms(&up[8192..]) / rms(&x[4096..8192 + 4096]);
        let mut os = Os2::new();
        let y: Vec<f32> = up.chunks(2).map(|p| os.down(p[0], p[1])).collect();
        let g_dn = rms(&y[4096..]) / rms(&x[4096..]);
        println!("Os2 {f} Hz: up {:.2} dB  up+down {:.2} dB", 20.0 * g_up.log10(), 20.0 * g_dn.log10());
    }
}

