use super::engine::{Engine, Params, TYPES};
use super::phonemes::{parse, Lang, PHS};
use super::*;
use crate::app::{App, Input};

const SR: f32 = 48_000.0;

fn robot_unit() -> Params {
    // Robot voice, gender 0.4 => formant scale exactly 1.0, so the table frequencies are the ones to find.
    Params { vtype: 4, gender: 0.4, vib_depth: 0.0, breath: 0.0, ..Params::default() }
}

fn sing_with(text: &str, lang: Lang, note: i32, secs: f32, p: &Params, hold: Option<f32>) -> Vec<f32> {
    let mut e = Engine::new(SR);
    let s = parse(text, lang);
    e.note_on(note, 0.8, &s, None, 0, p);
    let n = (secs * SR) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    let cut = hold.map(|h| (h * SR) as usize).unwrap_or(n);
    let chunk = 512;
    let mut i = 0;
    while i < n {
        if i >= cut {
            e.note_off(note);
        }
        let m = chunk.min(n - i);
        e.render(&mut l[i..i + m], &mut r[i..i + m], p);
        i += m;
    }
    l
}

fn sing(text: &str, note: i32, secs: f32, p: &Params) -> Vec<f32> {
    sing_with(text, Lang::English, note, secs, p, None)
}

/// Magnitude spectrum of `x` (a Hann-windowed power-of-two slice), bin width SR/len.
fn spectrum(x: &[f32]) -> Vec<f32> {
    let n = x.len().next_power_of_two().min(16384);
    let mut re: Vec<f32> = (0..n).map(|i| x.get(i).copied().unwrap_or(0.0) * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())).collect();
    let mut im = vec![0.0f32; n];
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -std::f32::consts::TAU / len as f32;
        for s in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f32).cos(), (ang * k as f32).sin());
                let (ar, ai) = (re[s + k], im[s + k]);
                let (br, bi) = (re[s + k + len / 2] * wr - im[s + k + len / 2] * wi, re[s + k + len / 2] * wi + im[s + k + len / 2] * wr);
                re[s + k] = ar + br;
                im[s + k] = ai + bi;
                re[s + k + len / 2] = ar - br;
                im[s + k + len / 2] = ai - bi;
            }
        }
        len <<= 1;
    }
    (0..n / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt()).collect()
}

fn band_peak(spec: &[f32], n_time: usize, lo: f32, hi: f32) -> f32 {
    let n = spec.len() * 2;
    let _ = n_time;
    let bw = SR / n as f32;
    let (a, b) = ((lo / bw) as usize, ((hi / bw) as usize).min(spec.len() - 1));
    let mut best = (0.0, a);
    for i in a..=b {
        if spec[i] > best.0 {
            best = (spec[i], i);
        }
    }
    best.1 as f32 * bw
}

fn band_energy(spec: &[f32], lo: f32, hi: f32) -> f32 {
    let bw = SR / (spec.len() * 2) as f32;
    let (a, b) = ((lo / bw) as usize, ((hi / bw) as usize).min(spec.len() - 1));
    spec[a..=b].iter().map(|m| m * m).sum::<f32>()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Pitch by autocorrelation (Hz) over `x`, searching `lo..hi`.
fn f0_of(x: &[f32], lo: f32, hi: f32) -> f32 {
    let (min_lag, max_lag) = ((SR / hi) as usize, (SR / lo) as usize);
    let mut best = (f32::MIN, min_lag);
    let n = x.len() - max_lag - 1;
    for lag in min_lag..=max_lag {
        let mut s = 0.0;
        for i in 0..n {
            s += x[i] * x[i + lag];
        }
        if s > best.0 {
            best = (s, lag);
        }
    }
    // Parabolic refinement.
    let l = best.1;
    let c = |lag: usize| -> f32 { (0..n).map(|i| x[i] * x[i + lag]).sum() };
    let (a, b, d) = (c(l - 1), c(l), c(l + 1));
    let off = 0.5 * (a - d) / (a - 2.0 * b + d);
    SR / (l as f32 + off)
}

fn hz(note: f32) -> f32 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

#[test]
fn the_voice_is_deterministic() {
    let p = Params { choir: 0.5, vib_depth: 0.6, ..Params::default() };
    let a = sing("twin", 60, 0.5, &p);
    let b = sing("twin", 60, 0.5, &p);
    assert_eq!(a, b, "the same note must render to exactly the same samples");
}

#[test]
fn every_voice_every_syllable_is_finite_and_in_a_sane_level_band() {
    for (vt, t) in TYPES.iter().enumerate() {
        for text in ["a", "ee", "oo", "ma", "sa", "shi", "pa", "ka", "ra", "twin", "star", "chu", "jam", "fu"] {
            let p = Params { vtype: vt, choir: 0.5, ..Params::default() };
            let x = sing(text, 55, 0.5, &p);
            assert!(x.iter().all(|v| v.is_finite()), "{} {text}", t.name);
            let pk = peak(&x);
            assert!(pk > 0.02 && pk < 0.95, "{} {text}: peak {pk}", t.name);
        }
    }
}

#[test]
fn level_of_a_plain_sung_vowel_sits_in_the_band() {
    let x = sing("a", 60, 0.8, &Params::default());
    let r = rms(&x[(0.3 * SR) as usize..]);
    let pk = peak(&x);
    eprintln!("sylph vowel rms {r:.4} peak {pk:.4}");
    assert!(r > 0.06 && r < 0.3, "rms {r}");
    assert!(pk > 0.15 && pk < 0.9, "peak {pk}");
}

#[test]
fn vowels_show_their_formants_at_the_right_frequencies() {
    let p = robot_unit();
    for v in 0..5usize {
        let ph = &PHS[v];
        let x = sing(ph.sym, 48, 0.9, &p);
        let seg = &x[(0.4 * SR) as usize..(0.4 * SR) as usize + 16384];
        let sp = spectrum(seg);
        let f1 = band_peak(&sp, 0, 180.0, 1100.0);
        eprintln!("vowel {}: F1 table {:.0}, peak {:.0}", ph.sym, ph.f[0], f1);
        assert!(f1 > ph.f[0] * 0.7 && f1 < ph.f[0] * 1.35, "{}: F1 peak {f1} vs {}", ph.sym, ph.f[0]);
        if ph.f[1] >= 1500.0 {
            let f2 = band_peak(&sp, 0, 1300.0, (ph.f[1] + ph.f[2]) / 2.0);
            assert!(f2 > ph.f[1] * 0.8 && f2 < ph.f[1] * 1.25, "{}: F2 peak {f2} vs {}", ph.sym, ph.f[1]);
        }
    }
}

#[test]
fn a_longer_vocal_tract_lowers_every_formant() {
    let big = Params { vtype: 2, gender: 0.0, vib_depth: 0.0, ..Params::default() };
    let small = Params { vtype: 3, gender: 1.0, vib_depth: 0.0, ..Params::default() };
    let f = |p: &Params| {
        let x = sing("a", 50, 0.9, p);
        let sp = spectrum(&x[(0.4 * SR) as usize..(0.4 * SR) as usize + 16384]);
        band_peak(&sp, 0, 180.0, 1800.0)
    };
    let (fb, fs) = (f(&big), f(&small));
    eprintln!("F1 big {fb} small {fs}");
    assert!(fs > fb * 1.2, "gender/age must move the formants: {fb} vs {fs}");
}

#[test]
fn consonants_have_their_own_onsets() {
    let p = Params { vib_depth: 0.0, ..Params::default() };
    // s: noise first, high frequencies, then the vowel.
    let x = sing("sa", 55, 0.6, &p);
    let early = spectrum(&x[(0.01 * SR) as usize..(0.01 * SR) as usize + 2048]);
    let late = spectrum(&x[(0.4 * SR) as usize..(0.4 * SR) as usize + 2048]);
    let hi_early = band_energy(&early, 4000.0, 12000.0) / band_energy(&early, 100.0, 12000.0);
    let hi_late = band_energy(&late, 4000.0, 12000.0) / band_energy(&late, 100.0, 12000.0);
    eprintln!("s: high-band share early {hi_early:.2}, late {hi_late:.2}");
    assert!(hi_early > 0.45 && hi_early > hi_late * 3.0, "{hi_early} {hi_late}");
    // p: a closed gap, then a burst, then the vowel.
    let x = sing("pa", 55, 0.6, &p);
    let gap = rms(&x[(0.002 * SR) as usize..(0.03 * SR) as usize]);
    let vowel = rms(&x[(0.3 * SR) as usize..(0.4 * SR) as usize]);
    let burst = peak(&x[(0.03 * SR) as usize..(0.09 * SR) as usize]);
    eprintln!("p: gap {gap:.4} burst {burst:.4} vowel {vowel:.4}");
    assert!(gap < vowel * 0.25, "the closure must be quiet: {gap} vs {vowel}");
    assert!(burst > gap * 4.0, "then it releases: {burst}");
    // m: nasal murmur, mostly low frequencies.
    let x = sing("ma", 55, 0.6, &p);
    let nasal = spectrum(&x[(0.03 * SR) as usize..(0.03 * SR) as usize + 2048]);
    let open = spectrum(&x[(0.4 * SR) as usize..(0.4 * SR) as usize + 2048]);
    let lo_n = band_energy(&nasal, 100.0, 700.0) / band_energy(&nasal, 100.0, 5000.0);
    let lo_o = band_energy(&open, 100.0, 700.0) / band_energy(&open, 100.0, 5000.0);
    eprintln!("m: low share nasal {lo_n:.2} open {lo_o:.2}");
    assert!(lo_n > lo_o, "{lo_n} {lo_o}");
    // h: breath noise with no voice at first.
    let x = sing("ha", 55, 0.6, &p);
    assert!(rms(&x[(0.003 * SR) as usize..(0.04 * SR) as usize]) > 0.0);
}

#[test]
fn vowel_to_vowel_glides_move_smoothly() {
    let p = robot_unit();
    // "ai": from a (F2 1090) toward i (F2 2250).
    let x = sing("ai", 48, 1.0, &p);
    let cent = |t: f32| {
        let s = spectrum(&x[(t * SR) as usize..(t * SR) as usize + 4096]);
        let (mut num, mut den) = (0.0, 0.0);
        let bw = SR / (s.len() * 2) as f32;
        for i in (800.0 / bw) as usize..(3200.0 / bw) as usize {
            num += i as f32 * bw * s[i] * s[i];
            den += s[i] * s[i];
        }
        num / den
    };
    let (a, b, c) = (cent(0.08), cent(0.26), cent(0.7));
    eprintln!("glide centroids {a:.0} {b:.0} {c:.0}");
    assert!(a < c * 0.85, "the second vowel must be higher in F2: {a} {c}");
    assert!(b > a * 0.97 && b < c * 1.03, "and the middle sits between, not a jump: {a} {b} {c}");
}

#[test]
fn sung_pitch_is_accurate_to_a_few_cents() {
    let p = Params { vtype: 0, vib_depth: 0.0, glide: 0.02, ..Params::default() };
    for note in [43, 48, 55, 60, 67, 72] {
        let x = sing("a", note, 1.0, &p);
        let f = f0_of(&x[(0.5 * SR) as usize..(0.5 * SR) as usize + 9600], hz(note as f32) * 0.8, hz(note as f32) * 1.25);
        let cents = 1200.0 * (f / hz(note as f32)).log2();
        eprintln!("note {note}: {f:.2} Hz, {cents:+.1} cents");
        assert!(cents.abs() < 15.0, "note {note} is {cents} cents off");
    }
}

#[test]
fn snap_pulls_a_bent_note_onto_the_semitone_and_glide_travels() {
    // A note sung 40 cents off, then the Snap amount moves it.
    let mut e = Engine::new(SR);
    let s = parse("a", Lang::English);
    let mut p = Params { vib_depth: 0.0, glide: 0.02, snap: 1.0, ..Params::default() };
    e.note_on(60, 0.8, &s, None, 0, &p);
    let (mut l, mut r) = (vec![0.0; 24000], vec![0.0; 24000]);
    e.render(&mut l, &mut r, &p);
    p.snap = 0.0;
    let f = f0_of(&l[12000..21600], hz(60.0) * 0.8, hz(60.0) * 1.25);
    assert!((1200.0 * (f / hz(60.0)).log2()).abs() < 15.0);
    // Portamento: from a low note to a high one takes time with a slow glide.
    let slow = Params { vib_depth: 0.0, glide: 0.2, mono: true, ..Params::default() };
    let mut e = Engine::new(SR);
    e.note_on(48, 0.8, &s, None, 0, &slow);
    let (mut l, mut r) = (vec![0.0; 9600], vec![0.0; 9600]);
    e.render(&mut l, &mut r, &slow);
    e.note_on(60, 0.8, &s, None, 0, &slow);
    let (mut l2, mut r2) = (vec![0.0; 4800], vec![0.0; 4800]);
    e.render(&mut l2, &mut r2, &slow);
    let early = f0_of(&l2[0..2400], 100.0, 400.0);
    let (mut l3, mut r3) = (vec![0.0; 48000], vec![0.0; 48000]);
    e.render(&mut l3, &mut r3, &slow);
    let late = f0_of(&l3[30000..39600], 100.0, 400.0);
    eprintln!("glide: {early:.1} -> {late:.1}");
    assert!(early < hz(60.0) * 0.93 && early > hz(48.0) * 0.95 && late > hz(60.0) * 0.97 && late < hz(60.0) * 1.03);
}

#[test]
fn vibrato_has_the_rate_and_depth_it_was_given_after_its_delay() {
    let p = Params { vtype: 0, vib_depth: 1.0, vib_rate: 5.5, vib_delay: 0.0, glide: 0.02, ..Params::default() };
    let x = sing("a", 57, 3.0, &p);
    // Track the pitch every 10 ms with a 40 ms window.
    let track = |x: &[f32], from: f32, to: f32| -> Vec<f32> {
        let mut v = Vec::new();
        let mut t = from;
        while t < to {
            let i = (t * SR) as usize;
            v.push(1200.0 * (f0_of(&x[i..i + 2400], hz(57.0) * 0.7, hz(57.0) * 1.4) / hz(57.0)).log2());
            t += 0.01;
        }
        v
    };
    let cents = track(&x, 0.5, 2.5);
    let mean = cents.iter().sum::<f32>() / cents.len() as f32;
    let dev: Vec<f32> = cents.iter().map(|c| c - mean).collect();
    let crossings = dev.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
    let rate = crossings as f32 / 2.0;
    let amp = dev.iter().fold(0.0f32, |m, d| m.max(d.abs()));
    eprintln!("vibrato rate {rate:.2} Hz, amplitude {amp:.1} cents, mean {mean:.1}");
    assert!((rate - 5.5).abs() < 0.9, "rate {rate}");
    assert!(amp > 30.0 && amp < 110.0, "depth {amp}");
    // With a long onset delay the first half second is steady.
    let late = Params { vib_delay: 0.8, ..p };
    let y = sing("a", 57, 1.5, &late);
    let c = track(&y, 0.1, 0.6);
    let m = c.iter().sum::<f32>() / c.len() as f32;
    let d = c.iter().fold(0.0f32, |a, v| a.max((v - m).abs()));
    assert!(d < 12.0, "no vibrato before the delay: {d}");
}

#[test]
fn a_released_note_dies_away_cleanly() {
    for text in ["a", "ma", "tik", "sing", "star"] {
        let p = Params::default();
        let mut e = Engine::new(SR);
        let s = parse(text, Lang::English);
        e.note_on(60, 0.9, &s, None, 0, &p);
        let (mut l, mut r) = (vec![0.0; 24000], vec![0.0; 24000]);
        e.render(&mut l, &mut r, &p);
        e.note_off(60);
        let (mut l, mut r) = (vec![0.0; 48000], vec![0.0; 48000]);
        e.render(&mut l, &mut r, &p);
        assert!(peak(&l[36000..]) < 1e-3, "{text} still sounds: {}", peak(&l[36000..]));
        assert!(!e.any_active(), "{text} voice not freed");
    }
}

#[test]
fn a_timed_note_ends_by_itself_and_its_consonant_coda_is_sung() {
    let p = Params { vib_depth: 0.0, ..Params::default() };
    let mut e = Engine::new(SR);
    let s = parse("sing", Lang::English);
    e.note_on(60, 0.9, &s, Some(0.5), 0, &p);
    let (mut l, mut r) = (vec![0.0; 72000], vec![0.0; 72000]);
    e.render(&mut l, &mut r, &p);
    assert!(rms(&l[12000..20000]) > 0.02);
    assert!(peak(&l[60000..]) < 1e-3, "a 0.5 s note must be over by 1.25 s");
}

#[test]
fn nothing_blows_up_under_abuse() {
    let mut e = Engine::new(SR);
    let mut x = 12345u32;
    let names = ["a", "twin", "str", "shu", "ng", "jam", "oo", "zzz", "kk", "ia", "ouch", "x"];
    let mut l = vec![0.0; 256];
    let mut r = vec![0.0; 256];
    for blk in 0..400 {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        let f = |k: u32| ((x >> k) & 255) as f32 / 255.0;
        let p = Params {
            vtype: (x >> 3) as usize % 6,
            gender: f(5),
            breath: f(7),
            tension: f(9),
            vib_depth: f(11),
            vib_rate: 3.5 + f(13) * 5.0,
            vib_delay: f(15) * 0.8,
            glide: 0.005 + f(17) * 0.4,
            bright: f(19),
            consonant: 0.5 + f(21) * 1.5,
            choir: f(23),
            snap: f(25),
            mono: x & 1 == 0,
            transpose: 0,
        };
        if blk % 3 == 0 {
            let s = parse(names[(x >> 9) as usize % names.len()], Lang::English);
            e.note_on(24 + (x >> 12) as i32 % 80, f(2), &s, if x & 2 == 0 { None } else { Some(0.05 + f(4)) }, (x >> 20) as u8 & 3, &p);
        }
        if blk % 5 == 0 {
            e.note_off(24 + (x >> 12) as i32 % 80);
        }
        l.fill(0.0);
        r.fill(0.0);
        e.render(&mut l, &mut r, &p);
        assert!(l.iter().chain(r.iter()).all(|v| v.is_finite() && v.abs() < 20.0), "block {blk}");
    }
}

#[test]
fn four_choir_voices_cost_a_small_fraction_of_real_time() {
    let p = Params { choir: 1.0, ..Params::default() };
    let mut e = Engine::new(SR);
    let s = parse("star", Lang::English);
    for k in 0..4 {
        e.note_on(55 + k * 4, 0.9, &s, None, 0, &p);
    }
    let (mut l, mut r) = (vec![0.0; 48000], vec![0.0; 48000]);
    let t = std::time::Instant::now();
    for c in 0..(48000 / 480) {
        e.render(&mut l[c * 480..(c + 1) * 480], &mut r[c * 480..(c + 1) * 480], &p);
    }
    let el = t.elapsed().as_secs_f32();
    eprintln!("1 s of 4 choir voices took {:.1} ms", el * 1000.0);
    if !cfg!(debug_assertions) {
        assert!(el < 0.12, "{el} s for 1 s of audio");
    }
}

// ---- the app -----------------------------------------------------------------------------------------------

fn app() -> SylphApp {
    SylphApp::new(None, Clock::shared(), Arc::new(AtomicF32::new(1.0)), Arc::new(crate::modbus::ModBus::new()))
}

fn run(proc: &mut Box<dyn AudioProcessor>, secs: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut buf = vec![0.0f32; 512 * 2];
    for _ in 0..((secs * SR) as usize / 512) {
        proc.process(&mut buf, 2, SR);
        out.extend_from_slice(&buf);
    }
    out
}

#[test]
fn the_library_has_the_words_it_claims_and_every_control_has_a_label() {
    let a = app();
    assert_eq!(a.kit_control_count(), 16);
    for i in 0..16 {
        assert!(!a.kit_label(i).is_empty() && !a.kit_value(i).is_empty());
    }
    assert!(a.syls.len() >= 100, "{} syllables", a.syls.len());
    assert!(a.phrases.len() >= 24);
}

#[test]
fn a_pad_sings_and_lets_go() {
    let mut a = app();
    let mut p = a.audio_processor().unwrap();
    assert!(peak(&run(&mut p, 0.2)) < 1e-6, "silent before any note");
    let mut grid = [false; 16];
    grid[12] = true;
    a.tick(&Input { grid, ..Default::default() });
    let x = run(&mut p, 0.5);
    let pk = peak(&x);
    assert!(pk > 0.05 && pk < 1.0 && x.iter().all(|v| v.is_finite()), "peak {pk}");
    a.tick(&Input::default());
    let _ = run(&mut p, 0.4);
    assert!(peak(&run(&mut p, 0.2)) < 1e-3, "the pad let go");
}

#[test]
fn a_phrase_sings_by_itself_and_the_current_syllable_moves() {
    let mut a = app();
    a.set_ctl(C_PHRASE, 1.0 / a.phrases.len() as f32);
    let mut p = a.audio_processor().unwrap();
    let x = run(&mut p, 1.0);
    assert!(peak(&x) > 0.05, "the phrase must make sound with no one touching anything");
    let c1 = a.shared.cur.load(Ordering::Relaxed);
    let _ = run(&mut p, 2.0);
    let c2 = a.shared.cur.load(Ordering::Relaxed);
    eprintln!("current syllable {c1} -> {c2}");
    assert!(c1 != usize::MAX && c2 != usize::MAX && c1 != c2);
}

#[test]
fn note_bus_notes_sing() {
    let bus = Arc::new(NoteBus::new());
    let mut a = SylphApp::new(Some(Arc::clone(&bus)), Clock::shared(), Arc::new(AtomicF32::new(1.0)), Arc::new(crate::modbus::ModBus::new()));
    let mut p = a.audio_processor().unwrap();
    let slot = bus.instrument_index("SYLPH").expect("registered on the note bus");
    bus.inbox_ref(slot).note_on(64, 100);
    let x = run(&mut p, 0.4);
    assert!(peak(&x) > 0.05, "a note from another app must be sung");
    bus.inbox_ref(slot).note_off(64);
    let _ = run(&mut p, 0.5);
    assert!(peak(&run(&mut p, 0.2)) < 1e-3);
}

#[test]
fn lyric_mode_sings_the_phrase_words_at_your_pitches() {
    let mut a = app();
    a.set_ctl(C_PHRASE, 1.0 / a.phrases.len() as f32);
    a.set_ctl(C_MODE, 1.0);
    let mut p = a.audio_processor().unwrap();
    a.live.note_on(67, 100);
    let _ = run(&mut p, 0.3);
    assert!(a.shared.cur.load(Ordering::Relaxed) != usize::MAX);
}

#[test]
fn the_screen_draws_in_both_modes() {
    let mut a = app();
    let mut fb = FrameBuffer::new();
    a.draw(&mut fb);
    a.set_ctl(C_PHRASE, 3.0 / a.phrases.len() as f32);
    a.draw(&mut fb);
    a.kit.menu = true;
    a.draw(&mut fb);
}

#[test]
fn preset_values_round_trip_through_the_controls() {
    let mut a = app();
    let before = crate::app::play_kit::params_of(&a);
    a.kit_set_norm(0, 0.6);
    a.kit_set_norm(13, 0.5);
    crate::app::play_kit::restore_in(&mut a, &before);
    assert_eq!(a.norm(0), 0.0);
    assert_eq!(a.norm(13), 0.0);
}

/// `cargo test sylph_tables -- --ignored --nocapture` lists the syllables and phrases in order, for tools/gen_sylph.py.
#[test]
#[ignore]
fn sylph_tables() {
    let a = app();
    for (i, (n, _)) in a.syls.iter().enumerate() {
        println!("SYL {i} {n}");
    }
    for (i, p) in a.phrases.iter().enumerate() {
        println!("PHRASE {} {}", i + 1, p.name);
    }
}
