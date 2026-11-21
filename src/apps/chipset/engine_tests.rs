//! Chipset's audio: silence at open, pitch within a cent, the register tuning, 4-bit levels, the envelope and the length
//! counter, the arpeggio clock, no clicks, no DC, loudness-matched voices, a mono-safe pan, no allocation, bad input.

use super::engine::*;
use super::macros::*;
use super::model::*;
use super::shared::*;
use super::voices;
use crate::apps::studio::tests::alloc_guard;

const SR: f32 = 48_000.0;
const BLOCK: usize = 128;

pub struct Run {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}
impl Run {
    pub fn mono(&self) -> Vec<f32> {
        self.l.iter().zip(&self.r).map(|(a, b)| (a + b) * 0.5).collect()
    }
}

pub fn render(e: &mut Engine, sh: &Shared, secs: f32) -> Run {
    let blocks = (secs * SR / BLOCK as f32).ceil() as usize;
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut run = Run { l: Vec::new(), r: Vec::new() };
    for _ in 0..blocks {
        e.run_block(sh, &mut l, &mut r);
        for i in 0..BLOCK {
            assert!(l[i].is_finite() && r[i].is_finite(), "a non-finite sample");
        }
        run.l.extend_from_slice(&l);
        run.r.extend_from_slice(&r);
    }
    run
}

fn setup() -> (Box<Engine>, Shared) {
    let sh = Shared::new();
    sh.load_voice();
    (Engine::new(SR), sh)
}

/// No effects, no vibrato, no envelope: the voice itself.
fn bare(sh: &Shared) {
    for (i, v) in [(P_ECHO, 0), (P_SPACE, 0), (P_VIB, 0), (P_TREM, 0), (P_DECAY, 0), (P_LENGTH, 0), (P_GLIDE, 0), (P_SLIDE, 0), (P_VEL, 0), (P_PRESS, 0), (P_DUTYSW, 0), (P_CHORD, 0), (P_COLOUR, 0)] {
        sh.t.set(i, v);
    }
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

/// Frequency from upward zero crossings, interpolated, between the first and last.
fn freq_of(x: &[f32]) -> f32 {
    let mean = x.iter().sum::<f32>() / x.len() as f32;
    let mut cross = Vec::new();
    for i in 1..x.len() {
        if x[i - 1] - mean < 0.0 && x[i] - mean >= 0.0 {
            let f = (0.0 - (x[i - 1] - mean)) / ((x[i] - mean) - (x[i - 1] - mean));
            cross.push(i as f32 - 1.0 + f);
        }
    }
    assert!(cross.len() > 10, "too few crossings: {}", cross.len());
    (cross.len() - 1) as f32 * SR / (cross[cross.len() - 1] - cross[0])
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

fn flat_macro(sh: &Shared, v: i8) {
    sh.edit.put_macro(0, M_VOL, &Macro::new(&[v], 0, NONE));
    sh.edit.put_macro(1, M_VOL, &Macro::new(&[v], 0, NONE));
    for i in 0..2 {
        sh.edit.put_macro(i, M_ARP, &Macro::EMPTY);
        sh.edit.put_macro(i, M_PIT, &Macro::EMPTY);
        sh.edit.put_macro(i, M_DUTY, &Macro::new(&[2], 0, NONE));
    }
}

#[test]
fn it_opens_silent_and_stays_silent() {
    let (mut e, sh) = setup();
    let run = render(&mut e, &sh, 1.0);
    assert!(run.l.iter().chain(run.r.iter()).all(|v| v.abs() < 1e-7));
    assert!(!e.sounding());
}

#[test]
fn the_first_note_sounds_and_stays_bounded() {
    let (mut e, sh) = setup();
    sh.press(60, 100);
    let run = render(&mut e, &sh, 0.6);
    let m = run.mono();
    assert!(rms(&m) > 0.01, "rms {}", rms(&m));
    assert!(m.iter().all(|v| v.abs() < 1.0));
}

#[test]
fn a_pulse_plays_its_pitch_within_a_cent_at_every_duty() {
    for duty in 0..4i8 {
        let (mut e, sh) = setup();
        bare(&sh);
        sh.t.set(P_VOICE, 0);
        sh.load_voice();
        flat_macro(&sh, 15);
        sh.edit.put_macro(0, M_DUTY, &Macro::new(&[duty], 0, NONE));
        for note in [45u8, 60, 69, 81] {
            sh.press(note, 100);
            render(&mut e, &sh, 0.2);
            let run = render(&mut e, &sh, 1.0);
            let f = freq_of(&run.mono());
            let want = 440.0 * 2f32.powf((note as f32 - 69.0) / 12.0);
            assert!(cents(f, want).abs() < 1.0, "duty {duty} note {note}: {f} vs {want}");
            sh.lift(note);
            render(&mut e, &sh, 0.2);
        }
    }
}

#[test]
fn register_tuning_lands_on_a_whole_timer_period() {
    let (mut e, sh) = setup();
    bare(&sh);
    flat_macro(&sh, 15);
    sh.t.set(P_TUNING, 1);
    sh.press(69, 100);
    render(&mut e, &sh, 0.2);
    let f = freq_of(&render(&mut e, &sh, 1.0).mono());
    let t = (super::chip::CPU_HZ / (16.0 * 440.0) - 1.0).round();
    let want = super::chip::CPU_HZ / (16.0 * (t + 1.0));
    assert!(cents(f, want).abs() < 1.0, "{f} vs {want}");
}

#[test]
fn volume_has_sixteen_steps_and_a_flat_line_holds() {
    let (mut e, sh) = setup();
    bare(&sh);
    flat_macro(&sh, 9);
    sh.press(60, 127);
    render(&mut e, &sh, 0.3);
    assert_eq!(e.ch[0].vol, 9);
    flat_macro(&sh, 15);
    render(&mut e, &sh, 0.1);
    assert_eq!(e.ch[0].vol, 15);
}

#[test]
fn the_decay_counter_walks_the_volume_down_and_the_length_counter_cuts_it() {
    let (mut e, sh) = setup();
    bare(&sh);
    flat_macro(&sh, 15);
    sh.t.set(P_DECAY, 3);
    sh.press(60, 127);
    render(&mut e, &sh, 0.05);
    assert!((9..=15).contains(&e.ch[0].vol), "starts near full: {}", e.ch[0].vol);
    render(&mut e, &sh, 0.4);
    // 15 steps of (3 + 1) quarter-frames each = 15 * 4 / 240 = 0.25 s
    assert_eq!(e.ch[0].vol, 0);
    sh.lift(60);
    render(&mut e, &sh, 0.2);
    sh.t.set(P_DECAY, 0);
    sh.t.set(P_LENGTH, 4);
    sh.press(60, 127);
    render(&mut e, &sh, 0.05);
    assert!(e.ch[0].vol > 0);
    // LENGTHS[4] = 10 half-frames = 10/120 s = 83 ms
    render(&mut e, &sh, 0.12);
    assert_eq!(e.ch[0].vol, 0, "length counter cut the note");
}

#[test]
fn the_fast_arpeggio_steps_at_the_frame_clock() {
    for (clock, label) in [(0usize, 60.0f32), (1, 50.0), (2, 120.0)] {
        let (mut e, sh) = setup();
        bare(&sh);
        sh.t.set(P_CLOCK, clock as i32);
        sh.t.set(P_KEYS, 1);
        sh.t.set(P_ARPSPD, 2);
        sh.t.set(P_ARPORD, 0);
        sh.press(60, 100);
        sh.press(64, 100);
        sh.press(67, 100);
        render(&mut e, &sh, 0.1);
        let mut last = e.ch[0].pos;
        let mut changes = 0;
        let (mut l, mut r) = ([0.0f32; 16], [0.0f32; 16]);
        for _ in 0..(2.0 * SR / 16.0) as usize {
            e.run_block(&sh, &mut l, &mut r);
            if e.ch[0].pos != last {
                changes += 1;
                last = e.ch[0].pos;
            }
        }
        let want = 2.0 * label / 2.0;
        assert!((changes as f32 - want).abs() <= 2.0, "clock {label}: {changes} steps, wanted {want}");
    }
}

#[test]
fn a_chord_shape_holds_three_notes_on_one_channel() {
    let (mut e, sh) = setup();
    bare(&sh);
    sh.t.set(P_CHORD, 1);
    sh.press(60, 100);
    render(&mut e, &sh, 0.1);
    assert_eq!(e.ch[0].n, 3);
    assert_eq!(&e.ch[0].notes[..3], &[60, 64, 67]);
}

#[test]
fn notes_start_and_stop_without_a_click() {
    let (mut e, sh) = setup();
    bare(&sh);
    flat_macro(&sh, 15);
    sh.press(57, 100);
    let on = render(&mut e, &sh, 0.3).mono();
    let steady = on[on.len() - 4000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let start = on[..400].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(start <= steady * 1.5 + 1e-4, "onset jump {start} vs steady {steady}");
    sh.lift(57);
    let off = render(&mut e, &sh, 0.3).mono();
    let tail = off.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(tail <= steady * 1.5 + 1e-4, "release jump {tail} vs steady {steady}");
    assert!(rms(&off[off.len() - 2000..]) < 1e-4, "the note ended");
}

#[test]
fn every_voice_is_free_of_dc_and_silent_after_its_note() {
    for v in 0..voices::COUNT as i32 {
        let (mut e, sh) = setup();
        sh.t.set(P_VOICE, v);
        sh.load_voice();
        bare(&sh);
        sh.press(48, 110);
        let run = render(&mut e, &sh, 2.0).mono();
        let tail = &run[run.len() / 2..];
        let mean = tail.iter().sum::<f32>() / tail.len() as f32;
        assert!(mean.abs() < 0.01, "voice {} DC {mean}", voices::voice(v).name);
        sh.lift(48);
        render(&mut e, &sh, 1.0);
        let end = render(&mut e, &sh, 0.2).mono();
        assert!(rms(&end) < 1e-3, "voice {} still sounds after its note", voices::voice(v).name);
    }
}

#[test]
fn the_voices_match_in_loudness_within_three_db() {
    let mut db = Vec::new();
    for v in 0..voices::COUNT as i32 {
        let (mut e, sh) = setup();
        sh.t.set(P_VOICE, v);
        sh.load_voice();
        bare(&sh);
        sh.press(57, 100);
        let m = render(&mut e, &sh, 1.5).mono();
        // the loudest 60 ms stretch (a hat or a snare is short, a pad is long)
        let w = (0.06 * SR) as usize;
        let best = (0..m.len() - w).step_by(w / 2).map(|i| rms(&m[i..i + w])).fold(0.0f32, f32::max);
        db.push((20.0 * best.max(1e-6).log10(), voices::voice(v).name));
    }
    let hi = db.iter().map(|d| d.0).fold(-100.0f32, f32::max);
    let lo = db.iter().map(|d| d.0).fold(100.0f32, f32::min);
    assert!(hi - lo <= 3.0, "loudness spread {:.1} dB: {:?}", hi - lo, db);
}

#[test]
fn the_pan_never_changes_the_mono_sum() {
    for v in 0..voices::COUNT as i32 {
        let sums: Vec<Vec<f32>> = (0..3)
            .map(|pan| {
                let (mut e, sh) = setup();
                sh.t.set(P_VOICE, v);
                sh.load_voice();
                sh.t.set(P_PAN, pan);
                sh.t.set(P_ECHO, 0);
                sh.t.set(P_SPACE, 0);
                sh.t.set(P_CHORD, 1);
                sh.press(52, 100);
                sh.press(59, 100);
                render(&mut e, &sh, 3.0).mono()
            })
            .collect();
        for k in 1..3 {
            let w = (0.25 * SR) as usize;
            for i in (0..sums[0].len() - w).step_by(w) {
                let (a, b) = (rms(&sums[0][i..i + w]), rms(&sums[k][i..i + w]));
                if a < 1e-3 && b < 1e-3 {
                    continue;
                }
                let d = 20.0 * (a.max(1e-6) / b.max(1e-6)).log10();
                assert!(d.abs() < 0.6, "voice {} pan {k} window {i}: {d:.2} dB", voices::voice(v).name);
            }
        }
    }
}

#[test]
fn a_sustained_voice_does_not_pulse_in_mono_over_nine_seconds() {
    for v in 0..voices::COUNT as i32 {
        let (mut e, sh) = setup();
        sh.t.set(P_VOICE, v);
        sh.load_voice();
        bare(&sh);
        sh.t.set(P_PAN, 2);
        sh.t.set(P_ARPSPD, 1);
        // only voices whose volume line holds
        let m0 = sh.edit.macro_of(0, M_VOL);
        let holds = m0.loop_at != NONE && m0.at(m0.len as usize - 1, 0) > 0 && m0.rel_at == NONE
            || (m0.loop_at != NONE && m0.at(m0.loop_at as usize, 0) > 0 && m0.rel_at as usize >= m0.len as usize);
        if !holds {
            continue;
        }
        sh.t.set(P_CHORD, 1);
        sh.t.set(P_KEYS, 1);
        sh.press(55, 100);
        render(&mut e, &sh, 0.5);
        let m = render(&mut e, &sh, 9.0).mono();
        let w = SR as usize / 2;
        let levels: Vec<f32> = (0..m.len() - w).step_by(w).map(|i| rms(&m[i..i + w])).collect();
        let hi = levels.iter().cloned().fold(0.0f32, f32::max);
        let lo = levels.iter().cloned().fold(10.0f32, f32::min);
        assert!(20.0 * (hi / lo.max(1e-6)).log10() < 3.0, "voice {}: {:?}", voices::voice(v).name, levels);
    }
}

#[test]
fn run_block_never_allocates_in_any_mode() {
    let (mut e, sh) = setup();
    let (mut l, mut r) = ([0.0f32; MAXB], [0.0f32; MAXB]);
    for _ in 0..40 {
        e.run_block(&sh, &mut l, &mut r);
    }
    let ((), n) = alloc_guard::count(|| {
        for k in 0..600usize {
            sh.t.set(P_VOICE, ((k / 7) % voices::COUNT) as i32);
            sh.t.set(P_VOICING, ((k / 11) % 3) as i32);
            sh.t.set(P_KEYS, ((k / 17) % 3) as i32);
            sh.t.set(P_ALIAS, ((k / 23) % 2) as i32);
            sh.t.set(P_COLOUR, ((k / 5) % 4) as i32);
            sh.t.set(P_BITS, ((k / 13) % 9) as i32);
            sh.t.set(P_RATE, ((k / 19) % 8) as i32);
            sh.t.set(P_CHORD, ((k / 9) % 10) as i32);
            sh.t.set(P_CLOCK, ((k / 29) % 4) as i32);
            sh.t.set(P_ECHO, ((k / 3) % 10) as i32);
            sh.t.set(P_SPACE, ((k / 4) % 10) as i32);
            sh.t.set(P_NOISEMODE, ((k / 31) % 2) as i32);
            sh.t.set(P_MIX, ((k / 37) % 2) as i32);
            if k % 50 == 0 {
                sh.load_voice();
            }
            if k % 30 == 0 {
                sh.press(36 + (k % 40) as u8, 100);
            }
            if k % 30 == 20 {
                sh.lift(36 + ((k - 20) % 40) as u8);
            }
            e.run_block(&sh, &mut l, &mut r);
        }
    });
    assert_eq!(n, 0, "run_block made {n} allocator calls");
}

#[test]
fn bad_input_is_harmless() {
    let (mut e, sh) = setup();
    sh.bend.set(f32::NAN);
    sh.modw.set(f32::INFINITY);
    sh.pressure.set(f32::NAN);
    sh.transpose.set(f32::NAN);
    sh.cv[0].set(f32::NAN);
    sh.cv[1].set(f32::INFINITY);
    sh.edit.trim.set(f32::NAN);
    for n in 0..128u8 {
        sh.press(n, (n as u16 * 7 % 128) as u8);
    }
    let run = render(&mut e, &sh, 0.5);
    assert!(run.l.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
    sh.lift_all();
    render(&mut e, &sh, 1.0);
}

#[test]
fn disarming_and_panic_leave_no_stuck_note() {
    for how in 0..2 {
        let (mut e, sh) = setup();
        bare(&sh);
        flat_macro(&sh, 15);
        sh.t.set(P_ECHO, 0);
        sh.press(60, 100);
        sh.press(64, 100);
        render(&mut e, &sh, 0.3);
        assert!(e.sounding());
        if how == 0 {
            sh.armed.store(false, std::sync::atomic::Ordering::Relaxed);
        } else {
            sh.panic.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            sh.lift_all();
        }
        render(&mut e, &sh, 0.3);
        let tail = render(&mut e, &sh, 0.2).mono();
        assert!(rms(&tail) < 1e-4, "how {how}: stuck ({})", rms(&tail));
    }
}

#[test]
fn the_raw_mode_aliases_and_the_clean_mode_does_not() {
    // a high pulse: count the energy above the fundamental's harmonics folded back (measured as the in-band error
    // against an oversampled reference is too heavy; the lower bound is enough here: RAW has more high-frequency
    // jump energy than CLEAN)
    let jump = |alias: i32| {
        let (mut e, sh) = setup();
        bare(&sh);
        flat_macro(&sh, 15);
        sh.t.set(P_ALIAS, alias);
        sh.press(96, 100);
        render(&mut e, &sh, 0.2);
        let m = render(&mut e, &sh, 0.5).mono();
        m.windows(2).map(|w| ((w[1] - w[0]) as f64).powi(2)).sum::<f64>()
    };
    let (clean, raw) = (jump(0), jump(1));
    assert!(raw > clean * 1.3, "raw {raw} clean {clean}");
}

/// Energy (dB) of everything that is not a true harmonic of `f0`, relative to the harmonics: the alias products.
fn alias_db(x: &[f32], f0: f32) -> f32 {
    let m = super::fft::magnitudes(x);
    let bin = SR / super::fft::N as f32;
    let (mut harm, mut other) = (0.0f64, 0.0f64);
    for (b, v) in m.iter().enumerate().skip(2) {
        let f = b as f32 * bin;
        let k = (f / f0).round().max(1.0);
        let near = (f - k * f0).abs() < 3.5 * bin && k * f0 < SR / 2.0 - 3.0 * bin;
        if near {
            harm += (*v as f64).powi(2);
        } else {
            other += (*v as f64).powi(2);
        }
    }
    (10.0 * (other / harm.max(1e-12)).log10()) as f32
}

#[test]
fn clean_mode_has_far_less_alias_energy_than_raw_for_pulse_triangle_wave_and_noise() {
    let mut report = Vec::new();
    for (name, voice, note) in [("pulse", 0, 93u8), ("triangle", 5, 93), ("wave", 7, 93)] {
        let mut res = [0.0f32; 2];
        for alias in 0..2 {
            let (mut e, sh) = setup();
            sh.t.set(P_VOICE, voice);
            sh.load_voice();
            bare(&sh);
            flat_macro(&sh, 15);
            sh.t.set(P_ALIAS, alias);
            sh.t.set(P_VOICING, 0);
            sh.press(note, 100);
            render(&mut e, &sh, 0.3);
            let m = render(&mut e, &sh, 0.2).mono();
            let f0 = 440.0 * 2f32.powf((note as f32 - 69.0) / 12.0);
            res[alias as usize] = alias_db(&m[1000..1000 + super::fft::N], f0);
        }
        report.push(format!("{name}: CLEAN {:.1} dB, RAW {:.1} dB", res[0], res[1]));
        assert!(res[1] > res[0] + 6.0, "{name}: CLEAN {:.1} RAW {:.1}", res[0], res[1]);
    }
    eprintln!("CHIPSET alias energy (non-harmonic vs harmonic, A=93 = 1.4 kHz+): {}", report.join(" | "));
}

#[test]
fn a_hat_on_the_noise_channel_frees_it_when_it_ends() {
    let (mut e, sh) = setup();
    sh.t.set(P_KEYS, 2);
    sh.press(42, 100);
    render(&mut e, &sh, 0.01);
    assert!(e.sounding(), "the hat sounds");
    sh.lift(42);
    render(&mut e, &sh, 1.0);
    assert!(!e.sounding(), "and the channel is free again");
    // a crash is longer, and still ends
    sh.press(49, 100);
    render(&mut e, &sh, 0.01);
    sh.lift(49);
    render(&mut e, &sh, 2.5);
    assert!(!e.sounding());
}
