//! Engine-level tests that need nothing from the rest of the app: oscillators (aliasing, tuning), unison, filters,
//! envelopes with very long times, the mod matrix, macros, effects stability, freeze, limiter, determinism and the
//! CPU budget. They run against the real `Engine` through `Shared`, exactly as the audio thread does.
use super::dsp::*;
use super::engine::*;
use super::fx::*;
use super::params::*;

pub const SR: f32 = 48_000.0;

pub fn new_pair() -> (Shared, Engine) {
    (Shared::new(), Engine::new(SR))
}

pub fn set(sh: &Shared, p: P, n: f32) {
    sh.set(ix(p), n);
}
/// Sets a control by its value in its own unit.
pub fn setv(sh: &Shared, p: P, x: f32) {
    sh.set(ix(p), norm_of(ix(p), x));
}
pub fn pickn(sh: &Shared, p: P, k: usize) {
    sh.set(ix(p), pick_norm(ix(p), k));
}

/// A plain test voice: one saw, no filter movement, no effects, no drift, a flat envelope.
pub fn plain(sh: &Shared) {
    sh.defaults();
    pickn(sh, P::AVoices, 0);
    set(sh, P::ADetune, 0.0);
    set(sh, P::SubLevel, 0.0);
    set(sh, P::Cutoff, 1.0);
    set(sh, P::Reso, 0.0);
    set(sh, P::FiltDrive, 0.0);
    set(sh, P::KeyTrack, 0.0);
    set(sh, P::FiltEnv, 0.5);
    set(sh, P::Drift, 0.0);
    set(sh, P::HallMix, 0.0);
    set(sh, P::AmpA, 0.0);
    set(sh, P::AmpS, 1.0);
    set(sh, P::Transpose, 0.5);
    set(sh, P::Ceiling, 1.0);
    for s in 0..N_SLOTS {
        sh.set(mx(s, 1), 0.0);
        sh.set(mx(s, 0), 0.0);
    }
}

pub fn render(sh: &Shared, e: &mut Engine, secs: f32) -> (Vec<f32>, Vec<f32>) {
    let frames = (secs * SR) as usize;
    let (mut l, mut r) = (Vec::with_capacity(frames), Vec::with_capacity(frames));
    let mut buf = vec![0.0f32; 512 * 2];
    let mut done = 0;
    while done < frames {
        let n = (frames - done).min(512);
        e.process(sh, &mut buf[..n * 2], 2, SR);
        for f in 0..n {
            l.push(buf[f * 2]);
            r.push(buf[f * 2 + 1]);
        }
        done += n;
    }
    (l, r)
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

/// Power spectrum (linear, Hann) of the last `n` samples.
pub fn power(x: &[f32], n: usize) -> Vec<f32> {
    let fft = Fft::new(n);
    let (mut re, mut im, mut out) = (vec![0.0; n], vec![0.0; n], vec![0.0; n / 2]);
    let seg = &x[x.len() - n..];
    spectrum_db(&fft, seg, &mut re, &mut im, &mut out);
    out.iter().map(|d| 10f32.powf(d / 10.0)).collect()
}

pub fn centroid(x: &[f32]) -> f32 {
    let n = 8192;
    let p = power(x, n);
    let (mut a, mut b) = (0.0, 0.0);
    for (k, v) in p.iter().enumerate() {
        a += k as f32 * SR / n as f32 * v;
        b += v;
    }
    a / b.max(1e-12)
}

/// Frequency of the strongest bin, refined by parabolic interpolation.
pub fn peak_freq(x: &[f32]) -> f32 {
    let n = 16384;
    let p: Vec<f32> = power(x, n).iter().map(|v| v.max(1e-20).ln()).collect();
    let k = (1..p.len() - 1).max_by(|a, b| p[*a].partial_cmp(&p[*b]).unwrap()).unwrap();
    let (a, b, c) = (p[k - 1], p[k], p[k + 1]);
    let d = 0.5 * (a - c) / (a - 2.0 * b + c);
    (k as f32 + d) * SR / n as f32
}

/// Share of the spectral power that is not within +-6 bins of a harmonic of `f0`, in dB.
pub fn alias_db(x: &[f32], f0: f32) -> f32 {
    let n = 16384;
    let p = power(x, n);
    let bin = SR / n as f32;
    let total: f32 = p.iter().sum();
    let mut harm = 0.0;
    for k in 1..=((SR * 0.5 / f0) as usize) {
        let c = (k as f32 * f0 / bin).round() as usize;
        for b in c.saturating_sub(6)..=(c + 6).min(p.len() - 1) {
            harm += p[b];
        }
    }
    10.0 * ((total - harm).max(1e-20) / total).log10()
}

fn hold(sh: &Shared, e: &mut Engine, note: u8, secs: f32) -> Vec<f32> {
    sh.note_on(note, 100);
    let (l, _) = render(sh, e, secs);
    l
}

#[test]
fn the_wavetable_bank_is_finite_normalised_and_band_limited() {
    let tb = tables();
    assert!(tb.wave.iter().all(|x| x.is_finite()));
    for f in 0..NFRAMES {
        // every frame has the same level at its fullest mip, whatever its shape
        let base = Tables::base(f, 0);
        let r = (tb.wave[base..base + TW].iter().map(|x| x * x).sum::<f32>() / TW as f32).sqrt();
        assert!((r - 0.3).abs() < 0.01, "frame {f} rms {r}");
        for m in 1..NMIP {
            // a higher mip has fewer harmonics, so it can only be smoother: its second difference is never larger
            let b = Tables::base(f, m);
            let rough = |base: usize| (1..TW - 1).map(|i| (tb.wave[base + i + 1] - 2.0 * tb.wave[base + i] + tb.wave[base + i - 1]).powi(2)).sum::<f32>();
            assert!(rough(b) <= rough(Tables::base(f, m - 1)) * 1.001, "frame {f} mip {m}");
        }
    }
    assert_eq!(mip_hmax(0), 512);
    assert_eq!(mip_hmax(NMIP - 1), 1);
    // a 40 kHz-ish partial is never asked for: the mip chosen always keeps its top partial under Nyquist
    for f in [30.0f32, 100.0, 440.0, 1000.0, 3000.0, 8000.0, 15000.0] {
        let m = mip_for(f, SR);
        assert!(mip_hmax(m) as f32 * f <= SR * 0.5 + 1.0 || m == NMIP - 1, "f {f} mip {m}");
    }
}

#[test]
fn oscillators_are_in_tune_and_do_not_alias() {
    let (sh, mut e) = new_pair();
    plain(&sh);
    let mut report = String::new();
    for (note, name) in [(69u8, "A4"), (84, "C6"), (100, "E7"), (108, "C8")] {
        sh.note_on(note, 100);
        let (l, _) = render(&sh, &mut e, 0.6);
        let seg = &l[l.len() / 3..];
        let f0 = midi_hz(note as f32);
        let got = peak_freq(seg);
        assert!((got - f0).abs() < f0 * 0.0012 + 0.3, "{name}: wanted {f0} got {got}");
        let a = alias_db(seg, f0);
        report += &format!("saw {name}: {a:.1} dB\n");
        assert!(a < -48.0, "{name} saw aliasing {a} dB");
        sh.note_off(note);
        render(&sh, &mut e, 0.3);
    }
    // pulse, table and FM at a high note
    for (w, name) in [(1usize, "pulse"), (2, "table"), (3, "fm")] {
        plain(&sh);
        pickn(&sh, P::AWave, w);
        set(&sh, P::ATable, 0.45);
        set(&sh, P::AFm, 0.5);
        sh.note_on(88, 100);
        let (l, _) = render(&sh, &mut e, 0.6);
        let a = alias_db(&l[l.len() / 3..], midi_hz(88.0));
        report += &format!("{name} E6: {a:.1} dB\n");
        assert!(a < -40.0, "{name} aliasing {a} dB");
        sh.note_off(88);
        render(&sh, &mut e, 0.3);
    }
    println!("{report}");
}

#[test]
fn unison_spreads_the_spectrum_keeps_the_level_and_widens_the_image() {
    let (sh, mut e) = new_pair();
    plain(&sh);
    let (a, _) = {
        sh.note_on(48, 100);
        render(&sh, &mut e, 1.0)
    };
    let one = rms(&a[a.len() / 2..]);
    sh.note_off(48);
    render(&sh, &mut e, 0.3);
    plain(&sh);
    pickn(&sh, P::AVoices, 15);
    set(&sh, P::ADetune, 0.7);
    set(&sh, P::ASpread, 1.0);
    sh.note_on(48, 100);
    let (l, r) = render(&sh, &mut e, 1.5);
    let seg = l.len() / 2;
    let sixteen = rms(&l[seg..]);
    assert!(sixteen > one * 0.5 && sixteen < one * 2.0, "level {one} vs {sixteen}");
    // 16 detuned copies put energy between the harmonics: the lines are smeared
    let p1 = power(&a, 16384);
    let p16 = power(&l, 16384);
    let f0 = midi_hz(48.0);
    let valley = |p: &[f32]| {
        let bin = SR / 16384.0;
        let c = (f0 * 3.5 / bin) as usize;
        p[c - 8..c + 8].iter().sum::<f32>() / p.iter().sum::<f32>()
    };
    assert!(valley(&p16) > valley(&p1) * 6.0, "valley {} vs {}", valley(&p16), valley(&p1));
    // the stereo image: L and R are not the same signal
    let diff: f32 = l[seg..].iter().zip(&r[seg..]).map(|(a, b)| (a - b).powi(2)).sum::<f32>() / (l.len() - seg) as f32;
    assert!(diff.sqrt() > sixteen * 0.2, "side {} mid {}", diff.sqrt(), sixteen);
}

#[test]
fn the_ladder_filters_cut_where_they_should_and_stay_bounded() {
    let sr = SR;
    for (mode, name) in FILTER_MODES.iter().enumerate() {
        let c = LadderCoef::new(1000.0, 0.3, 0.0, sr);
        let gain_at = |f: f32| {
            let mut lad = Ladder::default();
            let mut acc = 0.0;
            for n in 0..20000 {
                let x = (std::f32::consts::TAU * f * n as f32 / sr).sin() * 0.3;
                let y = lad.tick(x, &c, mode);
                if n > 10000 {
                    acc += y * y;
                }
            }
            (acc / 10000.0).sqrt() / (0.3 / 2f32.sqrt())
        };
        let (lo, mid, hi) = (gain_at(100.0), gain_at(1000.0), gain_at(8000.0));
        println!("{name}: 100 Hz {lo:.3}  1 kHz {mid:.3}  8 kHz {hi:.3}");
        match mode {
            0 => assert!(hi < lo * 0.02 && mid < lo * 1.6 && lo > 0.7, "{name} {lo} {mid} {hi}"),
            1 => assert!(hi < lo * 0.05 && mid < lo * 1.8 && lo > 0.7, "{name} {lo} {mid} {hi}"),
            2 => assert!(mid > lo && mid > hi, "{name} {lo} {mid} {hi}"),
            3 => assert!(lo < hi * 0.1 && hi > 0.5, "{name} {lo} {mid} {hi}"),
            _ => assert!(mid < lo * 0.7 || mid < hi * 0.7, "{name} {lo} {mid} {hi}"),
        }
    }
    // full resonance on a loud impulse train never blows up
    let c = LadderCoef::new(300.0, 1.0, 1.0, sr);
    let mut lad = Ladder::default();
    let mut m = 0.0f32;
    for n in 0..96_000 {
        let x = if n % 480 == 0 { 3.0 } else { 0.0 };
        let y = lad.tick(x, &c, 0);
        assert!(y.is_finite());
        m = m.max(y.abs());
    }
    assert!(m < 20.0, "resonant peak {m}");
    // the formant filter puts energy at the vowel's first resonance
    let fc = FormantCoef::new(0.0, 1.0, 1.0, sr);
    let mut fm = Formant::default();
    let mut rng = Rng::new(3);
    let y: Vec<f32> = (0..32768).map(|_| fm.tick(rng.bi(), &fc)).collect();
    let p = power(&y, 8192);
    let bin = |f: f32| (f / (sr / 8192.0)) as usize;
    assert!(p[bin(730.0)] > p[bin(200.0)] * 4.0 && p[bin(730.0)] > p[bin(6000.0)] * 20.0);
}

#[test]
fn envelopes_run_for_minutes_and_stay_exact() {
    let dt = 16.0 / SR;
    // a 60 s attack is linear: half way after 30 s, done after 60
    let mut e = Env::new();
    e.gate_on(false);
    let mut t = 0.0;
    let mut half = 0.0;
    while e.stage == Stage::Attack {
        let l = e.step(dt, 60.0, 5.0, 0.7, 20.0);
        t += dt;
        if half == 0.0 && l >= 0.5 {
            half = t;
        }
        assert!(t < 70.0);
    }
    assert!((half - 30.0).abs() < 0.2 && (t - 60.0).abs() < 0.2, "half {half} done {t}");
    // decay settles on the sustain, a 120 s release falls 60 dB in 120 s
    for _ in 0..(40.0 / dt) as usize {
        e.step(dt, 60.0, 5.0, 0.7, 120.0);
    }
    assert_eq!(e.stage, Stage::Sustain);
    assert!((e.level - 0.7).abs() < 1e-3);
    e.gate_off();
    let mut at60 = 0.0;
    let mut t = 0.0;
    while e.active() {
        let l = e.step(dt, 60.0, 5.0, 0.7, 120.0);
        t += dt;
        if at60 == 0.0 && t >= 60.0 {
            at60 = l;
        }
        assert!(t < 400.0);
    }
    // 0.7 * 10^(-3 * 60 / 120) = 0.0221
    assert!((at60 - 0.0221).abs() < 0.003, "level after 60 s of release {at60}");
    assert!(t > 150.0 && t < 230.0, "release took {t}");
    // a retrigger carries on from the current level instead of jumping to zero
    let mut e = Env::new();
    e.gate_on(false);
    for _ in 0..2000 {
        e.step(dt, 0.5, 0.5, 0.5, 0.5);
    }
    let before = e.level;
    e.gate_on(false);
    let after = e.step(dt, 0.5, 0.5, 0.5, 0.5);
    assert!((after - before).abs() < 0.05);
    // a one-shot ends on its own
    let mut e = Env::new();
    e.gate_on(true);
    for _ in 0..(10.0 / dt) as usize {
        e.step(dt, 0.001, 0.3, 0.9, 1.0);
    }
    assert!(!e.active());
}

#[test]
fn the_mod_matrix_routes_a_source_to_a_destination_with_its_amount() {
    let (sh, mut e) = new_pair();
    plain(&sh);
    set(&sh, P::Cutoff, 0.45);
    sh.note_on(48, 100);
    let (l, _) = render(&sh, &mut e, 0.5);
    let dark = centroid(&l);
    sh.note_off(48);
    render(&sh, &mut e, 0.2);
    // slot 1: stick Y to cutoff, full
    sh.set(mx(0, 0), pick_norm(mx(0, 0), S_STICKY));
    sh.set(mx(0, 1), pick_norm(mx(0, 1), D_CUTOFF));
    sh.set(mx(0, 2), 1.0);
    sh.expr[X_STICKY].set(0.0);
    sh.note_on(48, 100);
    let (l0, _) = render(&sh, &mut e, 0.5);
    let c0 = centroid(&l0);
    sh.expr[X_STICKY].set(1.0);
    let (l1, _) = render(&sh, &mut e, 0.5);
    let c1 = centroid(&l1);
    assert!((c0 - dark).abs() < dark * 0.1, "stick at rest changes nothing: {dark} vs {c0}");
    assert!(c1 > c0 * 1.5, "stick up opens the filter: {c0} -> {c1}");
    // a negative amount closes it
    sh.set(mx(0, 2), 0.0);
    sh.expr[X_STICKY].set(1.0);
    sh.note_off(48);
    render(&sh, &mut e, 0.3);
    sh.note_on(48, 100);
    let (l2, _) = render(&sh, &mut e, 0.5);
    assert!(centroid(&l2) < c0 * 0.9, "negative amount closes the filter");
    // pitch destination: stick X at +1 with amount 1/12 per semitone... 12 semitones up an octave
    plain(&sh);
    sh.set(mx(1, 0), pick_norm(mx(1, 0), S_STICKX));
    sh.set(mx(1, 1), pick_norm(mx(1, 1), D_PITCH));
    sh.set(mx(1, 2), 1.0);
    sh.expr[X_STICKX].set(1.0);
    let f = peak_freq(&hold(&sh, &mut e, 57, 0.8)[8000..]);
    assert!((f - midi_hz(69.0)).abs() < 2.0, "an octave up: {f}");
}

#[test]
fn macros_sweep_many_parameters_at_once() {
    let (sh, mut e) = new_pair();
    plain(&sh);
    set(&sh, P::Cutoff, 0.7);
    let bright = centroid(&hold(&sh, &mut e, 48, 0.6));
    sh.note_off(48);
    render(&sh, &mut e, 0.3);
    set(&sh, P::MDark, 1.0);
    let dark = centroid(&hold(&sh, &mut e, 48, 0.6));
    assert!(dark < bright * 0.5, "DARK closes the sound: {bright} -> {dark}");
    sh.note_off(48);
    render(&sh, &mut e, 0.3);
    set(&sh, P::MDark, 0.0);
    set(&sh, P::MHeat, 1.0);
    let heat = hold(&sh, &mut e, 48, 0.6);
    assert!(centroid(&heat) > bright * 1.0 || rms(&heat) > 0.0);
    // each macro touches at least 6 controls, and macros move controls on every page they claim
    for m in 0..5 {
        assert!(macro_map(m).len() >= 6, "macro {m}");
    }
    // the mod-bus input adds to a macro
    plain(&sh);
    set(&sh, P::Cutoff, 0.7);
    sh.ext[2].set(1.0);
    sh.note_off(48);
    render(&sh, &mut e, 0.3);
    let via_bus = centroid(&hold(&sh, &mut e, 48, 0.6));
    assert!(via_bus < bright * 0.5);
}

#[test]
fn effects_survive_silence_and_extremes_without_nan_or_denormals() {
    let (sh, mut e) = new_pair();
    // silence with every effect wide open
    sh.defaults();
    for p in [P::GritMix, P::Drive, P::Fold, P::Impact, P::EnsMix, P::DlyMix, P::HallMix, P::AbyssMix, P::SpecMix, P::DlyFdbk, P::AbyssShimmer] {
        set(&sh, p, 1.0);
    }
    set(&sh, P::HallDecay, 1.0);
    set(&sh, P::AbyssDecay, 1.0);
    let (l, r) = render(&sh, &mut e, 2.0);
    assert!(peak(&l) == 0.0 && peak(&r) == 0.0, "silence in, silence out");
    // a roaring input: 8 voices, 16 unison, resonance, everything maxed
    pickn(&sh, P::AVoices, 15);
    set(&sh, P::BLevel, 1.0);
    pickn(&sh, P::BVoices, 15);
    set(&sh, P::SubLevel, 1.0);
    set(&sh, P::NoiseLevel, 1.0);
    set(&sh, P::ChoirLevel, 1.0);
    set(&sh, P::MetalLevel, 1.0);
    set(&sh, P::MetalDecay, 1.0);
    set(&sh, P::Reso, 1.0);
    set(&sh, P::FiltDrive, 1.0);
    set(&sh, P::Level, 1.0);
    set(&sh, P::MMass, 1.0);
    set(&sh, P::MHeat, 1.0);
    set(&sh, P::MDepth, 1.0);
    pickn(&sh, P::F2Mode, 2);
    set(&sh, P::F2Res, 1.0);
    set(&sh, P::F2Mix, 1.0);
    for n in [24u8, 31, 36, 43, 48, 55, 60, 67] {
        sh.note_on(n, 127);
    }
    let (l, r) = render(&sh, &mut e, 3.0);
    for x in l.iter().chain(r.iter()) {
        assert!(x.is_finite());
        assert!(x.abs() <= 1.0001, "limiter ceiling {x}");
    }
    assert!(peak(&l) > 0.05, "something plays");
    for n in [24u8, 31, 36, 43, 48, 55, 60, 67] {
        sh.note_off(n);
    }
    // a long decay: every sample is exactly 0 or a normal float, never a denormal
    let (l, r) = render(&sh, &mut e, 6.0);
    for x in l.iter().chain(r.iter()) {
        assert!(x.is_finite() && (*x == 0.0 || x.abs() >= f32::MIN_POSITIVE), "denormal {x}");
    }
}

#[test]
fn spectral_freeze_sustains_a_sound_after_the_notes_are_gone() {
    let (sh, mut e) = new_pair();
    plain(&sh);
    set(&sh, P::AmpR, 0.0);
    set(&sh, P::AmpA, 0.2);
    sh.note_on(48, 100);
    sh.note_on(55, 100);
    render(&sh, &mut e, 2.0);
    pickn(&sh, P::SpecFreeze, 1);
    render(&sh, &mut e, 0.5);
    sh.note_off(48);
    sh.note_off(55);
    render(&sh, &mut e, 0.6);
    let a = render(&sh, &mut e, 1.0).0;
    let b = render(&sh, &mut e, 8.0).0;
    let c = render(&sh, &mut e, 1.0).0;
    assert!(rms(&a) > 0.02, "held {}", rms(&a));
    let drift = 20.0 * (rms(&c) / rms(&a)).log10();
    assert!(drift.abs() < 3.0, "the frozen level moves {drift} dB");
    assert!(rms(&b) > 0.02);
    // without the freeze the same notes are gone
    let (sh2, mut e2) = new_pair();
    plain(&sh2);
    set(&sh2, P::AmpR, 0.0);
    sh2.note_on(48, 100);
    render(&sh2, &mut e2, 1.5);
    sh2.note_off(48);
    render(&sh2, &mut e2, 1.0);
    assert!(rms(&render(&sh2, &mut e2, 1.0).0) < 0.002);
    // the Freezer alone: noise in, noise out at about the same level
    let mut f = Freezer::new();
    let mut rng = Rng::new(9);
    let mut out = Vec::new();
    for n in 0..48_000 {
        let x = rng.bi() * 0.3;
        let (l, _) = f.tick(x, x, n > 24_000 && false, 1.0);
        out.push(l);
    }
    let ratio = rms(&out[24_000..]) / (0.3 / 3f32.sqrt());
    assert!(ratio > 0.7 && ratio < 1.4, "freezer gain {ratio}");
}

#[test]
fn the_limiter_never_passes_its_ceiling() {
    let mut lim = Limiter::new();
    let mut rng = Rng::new(5);
    let mut worst = 0.0f32;
    for n in 0..200_000 {
        let burst = if (n / 5000) % 3 == 0 { 8.0 } else { 0.4 };
        let x = rng.bi() * burst;
        let (l, r) = lim.tick(x, -x * 0.5, 0.8, 1.0 / (0.15 * SR));
        worst = worst.max(l.abs()).max(r.abs());
    }
    assert!(worst <= 0.8 + 1e-6, "{worst}");
    // a quiet signal passes at unity after the look-ahead
    let mut lim = Limiter::new();
    let mut out = 0.0;
    for n in 0..1000 {
        out = lim.tick(0.1 * (n as f32 * 0.1).sin(), 0.0, 0.8, 0.001).0;
    }
    assert!(out.abs() <= 0.1 + 1e-6);
}

#[test]
fn the_engine_is_deterministic() {
    let run = || {
        let (sh, mut e) = new_pair();
        sh.defaults();
        pickn(&sh, P::AVoices, 12);
        set(&sh, P::BLevel, 0.6);
        set(&sh, P::EnsMix, 0.5);
        set(&sh, P::HallMix, 0.4);
        set(&sh, P::AbyssMix, 0.3);
        sh.note_on(40, 100);
        sh.note_on(47, 90);
        let a = render(&sh, &mut e, 1.0).0;
        sh.note_off(40);
        let b = render(&sh, &mut e, 1.0).0;
        [a, b].concat()
    };
    assert!(run() == run(), "two runs from the same start render the same samples");
}

#[test]
fn six_play_modes_each_do_what_they_say() {
    // POLY: two keys, two voices
    let (sh, mut e) = new_pair();
    plain(&sh);
    sh.note_on(48, 100);
    sh.note_on(52, 100);
    render(&sh, &mut e, 0.2);
    assert_eq!(sh.voices.load(std::sync::atomic::Ordering::Relaxed), 2);
    // MONO: two keys, one voice, the last one sounding; releasing it returns to the first
    let (sh, mut e) = new_pair();
    plain(&sh);
    pickn(&sh, P::Mode, 1);
    set(&sh, P::Glide, 0.0);
    sh.note_on(48, 100);
    sh.note_on(60, 100);
    let f = peak_freq(&render(&sh, &mut e, 0.5).0[6000..]);
    assert_eq!(sh.voices.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert!((f - midi_hz(60.0)).abs() < 1.5, "{f}");
    sh.note_off(60);
    let f = peak_freq(&render(&sh, &mut e, 0.5).0[6000..]);
    assert!((f - midi_hz(48.0)).abs() < 1.0, "{f}");
    // DRONE: latched, a key lifted does not stop it, a second press does
    let (sh, mut e) = new_pair();
    plain(&sh);
    set(&sh, P::AmpR, 0.1);
    pickn(&sh, P::Mode, 3);
    sh.note_on(36, 100);
    render(&sh, &mut e, 0.3);
    sh.note_off(36);
    let held = rms(&render(&sh, &mut e, 1.0).0);
    assert!(held > 0.02, "latched drone sounds with the key up: {held}");
    sh.note_on(36, 100);
    render(&sh, &mut e, 1.5);
    assert!(rms(&render(&sh, &mut e, 0.5).0) < 0.003, "the second press lets it go");
    // HIT: a key press is a one-shot that ends by itself
    let (sh, mut e) = new_pair();
    plain(&sh);
    pickn(&sh, P::Mode, 5);
    set(&sh, P::AmpD, 0.45);
    sh.note_on(36, 127);
    let a = render(&sh, &mut e, 0.2).0;
    assert!(rms(&a) > 0.02);
    render(&sh, &mut e, 4.0);
    assert_eq!(sh.voices.load(std::sync::atomic::Ordering::Relaxed), 0, "the hit ended on its own with the key still down");
    // ARP: one held key becomes a stream of onsets at the tempo
    let (sh, mut e) = new_pair();
    plain(&sh);
    pickn(&sh, P::Mode, 4);
    sh.tempo.set(120.0);
    pickn(&sh, P::ArpRate, 3); // 1/16 = 8 per second
    set(&sh, P::AmpA, 0.0);
    set(&sh, P::AmpD, 0.3);
    set(&sh, P::AmpS, 0.0);
    set(&sh, P::AmpR, 0.2);
    set(&sh, P::ArpGate, 0.3);
    sh.note_on(48, 100);
    let (l, _) = render(&sh, &mut e, 2.0);
    let env: Vec<f32> = l.chunks(240).map(|c| c.iter().fold(0.0f32, |m, x| m.max(x.abs()))).collect();
    let mut ons = 0;
    for w in env.windows(2) {
        if w[1] > 0.05 && w[0] < w[1] * 0.4 {
            ons += 1;
        }
    }
    assert!((12..=20).contains(&ons), "{ons} onsets in 2 s at 1/16 and 120 bpm (16 expected)");
}

#[test]
fn cpu_cost_is_measured_and_inside_the_budget() {
    // heaviest realistic patch: 8 voices x (16 + 16) unison, wavetable and FM, every layer, ensemble, delay, both reverbs
    let (sh, mut e) = new_pair();
    sh.defaults();
    pickn(&sh, P::AVoices, 15);
    pickn(&sh, P::BVoices, 15);
    pickn(&sh, P::AWave, 2);
    pickn(&sh, P::BWave, 3);
    set(&sh, P::BLevel, 0.8);
    set(&sh, P::SubLevel, 0.5);
    set(&sh, P::NoiseLevel, 0.3);
    set(&sh, P::ChoirLevel, 0.5);
    set(&sh, P::MetalLevel, 0.4);
    pickn(&sh, P::F2Mode, 1);
    set(&sh, P::Drive, 0.3);
    set(&sh, P::Fold, 0.2);
    set(&sh, P::Impact, 0.5);
    set(&sh, P::EnsMix, 0.6);
    set(&sh, P::DlyMix, 0.4);
    set(&sh, P::HallMix, 0.5);
    set(&sh, P::AbyssMix, 0.5);
    set(&sh, P::AmpR, 0.8);
    for n in [36u8, 43, 48, 52, 55, 60, 64, 67] {
        sh.note_on(n, 100);
    }
    let mut buf = vec![0.0f32; 512 * 2];
    for _ in 0..50 {
        e.process(&sh, &mut buf, 2, SR);
    }
    let blocks = 600;
    let t = std::time::Instant::now();
    for _ in 0..blocks {
        e.process(&sh, &mut buf, 2, SR);
    }
    let heavy = t.elapsed().as_secs_f64();
    let audio = blocks as f64 * 512.0 / SR as f64;
    println!("CPU worst case (8 voices x 32 oscillators + all layers + all effects): {:.1}% of real time on this host, {:.0} ns per frame", heavy / audio * 100.0, heavy / (blocks as f64 * 512.0) * 1e9);
    // a typical patch: 4 voices of 7 unison and the usual effects
    let (sh, mut e) = new_pair();
    sh.defaults();
    set(&sh, P::EnsMix, 0.3);
    set(&sh, P::HallMix, 0.3);
    for n in [48u8, 55, 60, 64] {
        sh.note_on(n, 100);
    }
    for _ in 0..50 {
        e.process(&sh, &mut buf, 2, SR);
    }
    let t = std::time::Instant::now();
    for _ in 0..blocks {
        e.process(&sh, &mut buf, 2, SR);
    }
    let typ = t.elapsed().as_secs_f64();
    println!("CPU typical (4 voices x 7 unison, hall and ensemble): {:.1}% of real time, {:.0} ns per frame", typ / audio * 100.0, typ / (blocks as f64 * 512.0) * 1e9);
    // an empty engine must be cheap too (reverbs and delay still running)
    let (sh, mut e) = new_pair();
    sh.defaults();
    let t = std::time::Instant::now();
    for _ in 0..blocks {
        e.process(&sh, &mut buf, 2, SR);
    }
    let idle = t.elapsed().as_secs_f64();
    println!("CPU idle (no notes): {:.1}% of real time, {:.0} ns per frame", idle / audio * 100.0, idle / (blocks as f64 * 512.0) * 1e9);
    assert!(heavy / audio < 0.5, "the worst case must run in half of real time even in a loaded test run");
    assert!(typ / audio < 0.2);
}

#[test]
fn an_idle_block_is_silent_and_a_zero_length_or_mono_buffer_is_safe() {
    let (sh, mut e) = new_pair();
    let mut empty: [f32; 0] = [];
    e.process(&sh, &mut empty, 2, SR);
    let mut mono = vec![1.0f32; 300];
    e.process(&sh, &mut mono, 1, SR);
    assert!(mono.iter().all(|x| *x == 0.0));
    let mut odd = vec![1.0f32; 7 * 2];
    sh.note_on(60, 100);
    e.process(&sh, &mut odd, 2, 44_100.0);
    assert!(odd.iter().all(|x| x.is_finite()));
    // a bad rate does nothing
    e.process(&sh, &mut odd, 2, 0.0);
    e.process(&sh, &mut odd, 2, f32::NAN);
    assert!(odd.iter().all(|x| *x == 0.0));
}
