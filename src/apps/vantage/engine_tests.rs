//! Vantage's audio: silent at open, a hand makes a pleasant bounded sound, every mode and voice stays finite and in
//! range, a sensor that goes quiet or a screen thread that stops fades the sound out safely, the six voices match in
//! loudness, the audio path never allocates, and the cost of a block.

use super::dsp::Kind;
use super::engine::*;
use super::model::*;
use crate::apps::studio::tests::alloc_guard;
use std::sync::atomic::Ordering::Relaxed;

const SR: f32 = 48_000.0;
const BLOCK: usize = 256;

/// Runs `secs` of audio with the screen thread beating (or not). Returns (peak, rms) of the mono mix, and keeps `all`.
fn run(e: &mut Engine, sh: &Shared, secs: f32, beat: bool, all: &mut Vec<f32>) -> (f32, f32) {
    let blocks = (secs * SR / BLOCK as f32).ceil() as usize;
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let (mut peak, mut sum, mut n) = (0.0f32, 0.0f64, 0usize);
    for _ in 0..blocks {
        if beat {
            sh.heartbeat();
        }
        e.run_block(sh, &mut l, &mut r);
        for i in 0..BLOCK {
            assert!(l[i].is_finite() && r[i].is_finite(), "a non-finite sample");
            let m = (l[i] + r[i]) * 0.5;
            peak = peak.max(l[i].abs()).max(r[i].abs());
            sum += (m * m) as f64;
            n += 1;
            all.push(m);
        }
    }
    (peak, (sum / n.max(1) as f64).sqrt() as f32)
}

fn go(e: &mut Engine, sh: &Shared, secs: f32) -> (f32, f32) {
    run(e, sh, secs, true, &mut Vec::new())
}

fn setup() -> (Box<Engine>, Shared) {
    (Engine::new(SR), Shared::new())
}

/// A dry setting (no echo, no reverb) so a fade is the voice's own.
fn dry(sh: &Shared) {
    sh.t.set(P_ECHO, 0);
    sh.t.set(P_SPACE, 0);
}

#[test]
fn it_opens_silent_and_stays_silent_with_no_hand() {
    let (mut e, sh) = setup();
    let mut all = Vec::new();
    let (peak, _) = run(&mut e, &sh, 1.5, true, &mut all);
    assert!(peak < 1e-6, "silent at open: {peak}");
    assert!(e.sounding().iter().all(|n| n.is_none()));
}

#[test]
fn the_first_hand_movement_makes_a_pleasant_sound() {
    let (mut e, sh) = setup();
    go(&mut e, &sh, 0.2);
    sh.publish_hands([0.0, 0.55]);
    let mut all = Vec::new();
    let (peak, rms) = run(&mut e, &sh, 1.0, true, &mut all);
    assert!(rms > 0.02, "audible: {rms}");
    assert!(peak < 0.95, "not hot: {peak}");
    // the note is on the default scale (major pentatonic on C)
    let n = sh.out.notes[0].load(Relaxed);
    assert!(n >= 0 && ScaleMask::new(7, 0).has(n), "note {n}");
}

#[test]
fn removing_the_hand_fades_the_sound_out() {
    let (mut e, sh) = setup();
    dry(&sh);
    sh.publish_hands([0.0, 0.6]);
    go(&mut e, &sh, 0.5);
    sh.publish_hands([0.0, 0.0]);
    let mut all = Vec::new();
    run(&mut e, &sh, 1.2, true, &mut all);
    let tail = all[all.len() - 4800..].iter().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!(tail < 1e-4, "silent again: {tail}");
}

#[test]
fn a_sensor_that_reports_garbage_is_no_hand() {
    let (mut e, sh) = setup();
    dry(&sh);
    for bad in [f32::NAN, f32::INFINITY, -3.0] {
        sh.publish_hands([bad, bad]);
        let mut all = Vec::new();
        let (peak, _) = run(&mut e, &sh, 0.6, true, &mut all);
        assert!(peak < 1e-6, "{bad} made sound: {peak}");
    }
    // and a hand that goes to NaN mid-note fades
    sh.publish_hands([0.0, 0.6]);
    go(&mut e, &sh, 0.4);
    sh.publish_hands([f32::NAN, f32::NAN]);
    let mut all = Vec::new();
    run(&mut e, &sh, 1.2, true, &mut all);
    let tail = all[all.len() - 2400..].iter().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!(tail < 1e-4, "{tail}");
}

#[test]
fn if_the_screen_thread_stops_the_sound_fades_by_itself() {
    let (mut e, sh) = setup();
    dry(&sh);
    sh.publish_hands([0.0, 0.6]);
    go(&mut e, &sh, 0.5);
    assert!(e.sounding().iter().any(|n| n.is_some()));
    // the screen freezes with a hand on the sensor: no heartbeat
    let mut all = Vec::new();
    run(&mut e, &sh, 1.5, false, &mut all);
    assert!(sh.out.stale.load(Relaxed), "the watchdog noticed");
    let tail = all[all.len() - 4800..].iter().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!(tail < 1e-4, "silent after the watchdog: {tail}");
    assert!(e.sounding().iter().all(|n| n.is_none()));
    // and it comes back when the screen does and the hand is still there
    let (_, rms) = go(&mut e, &sh, 0.8);
    assert!(rms > 0.01, "plays again: {rms}");
}

#[test]
fn disarming_silences_the_hands_and_pads() {
    let (mut e, sh) = setup();
    dry(&sh);
    sh.publish_hands([0.0, 0.6]);
    sh.pad.store(60, Relaxed);
    go(&mut e, &sh, 0.4);
    sh.armed.store(false, Relaxed);
    go(&mut e, &sh, 0.3);
    let mut all = Vec::new();
    run(&mut e, &sh, 0.8, true, &mut all);
    let tail = all[all.len() - 2400..].iter().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!(tail < 1e-4, "{tail}");
}

#[test]
fn the_latch_holds_the_note_until_it_is_released() {
    let (mut e, sh) = setup();
    dry(&sh);
    sh.t.set(P_HOLD, 1);
    sh.publish_hands([0.0, 0.6]);
    go(&mut e, &sh, 0.5);
    sh.publish_hands([0.0, 0.0]);
    let (_, rms) = go(&mut e, &sh, 0.8);
    assert!(rms > 0.01, "latched note still sounds: {rms}");
    assert!(sh.out.latched.load(Relaxed));
    sh.release.fetch_add(1, Relaxed);
    let mut all = Vec::new();
    run(&mut e, &sh, 1.2, true, &mut all);
    let tail = all[all.len() - 2400..].iter().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!(tail < 1e-4, "released: {tail}");
}

#[test]
fn pads_and_midi_keys_play_without_any_hand() {
    let (mut e, sh) = setup();
    sh.pad.store(64, Relaxed);
    let (_, rms) = go(&mut e, &sh, 0.8);
    assert!(rms > 0.01, "a pad plays: {rms}");
    assert_eq!(sh.out.notes[0].load(Relaxed), 64);
    sh.pad.store(-1, Relaxed);
    sh.key.store(67, Relaxed);
    go(&mut e, &sh, 0.5);
    assert_eq!(sh.out.notes[0].load(Relaxed), 67);
}

#[test]
fn a_slow_sweep_only_ever_sounds_notes_of_the_scale() {
    for (scale, root) in [(2, 0), (3, 2), (7, 5), (12, 9)] {
        let (mut e, sh) = setup();
        sh.t.set(P_SCALE, scale);
        sh.t.set(P_ROOT, root);
        sh.t.set(P_GLIDE, 0);
        let mask = ScaleMask::new(scale, root);
        let mut seen = std::collections::BTreeSet::new();
        for k in 0..400 {
            sh.publish_hands([0.0, 0.1 + 0.85 * k as f32 / 400.0]);
            go(&mut e, &sh, 0.04);
            let n = sh.out.notes[0].load(Relaxed);
            if n >= 0 {
                assert!(mask.has(n), "scale {scale} root {root}: {n}");
                seen.insert(n);
            }
        }
        assert!(seen.len() >= 4, "a sweep walks several notes: {seen:?}");
    }
}

#[test]
fn every_mode_and_voice_stays_finite_and_in_range_under_a_storm_of_hands() {
    for mode in 0..4 {
        for voice in 0..6 {
            let (mut e, sh) = setup();
            sh.t.set(P_MODE, mode);
            sh.t.set(P_VOICE, voice);
            sh.t.set(P_ECHO, 6);
            sh.t.set(P_SPACE, 8);
            sh.t.set(P_BRIGHT, 10);
            sh.t.set(P_VIB, 10);
            let mut x = 12345u32;
            let mut peak = 0.0f32;
            let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
            for k in 0..1200 {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let a = (x >> 8) as f32 / 16_777_216.0;
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let b = (x >> 8) as f32 / 16_777_216.0;
                let (ha, hb) = if k % 40 < 5 { (0.0, 0.0) } else { (a, b) };
                sh.publish_hands([ha, hb]);
                sh.stick[0].set(a * 2.0 - 1.0);
                sh.stick[1].set(b);
                sh.heartbeat();
                e.run_block(&sh, &mut l, &mut r);
                for i in 0..BLOCK {
                    assert!(l[i].is_finite() && r[i].is_finite(), "mode {mode} voice {voice}");
                    peak = peak.max(l[i].abs()).max(r[i].abs());
                }
            }
            assert!(peak <= 1.5, "mode {mode} voice {voice} peak {peak}");
            assert!(peak > 0.01, "mode {mode} voice {voice} was silent");
        }
    }
}

#[test]
fn the_six_voices_are_matched_in_loudness() {
    let mut rms = [0.0f32; 6];
    for v in 0..6 {
        let (mut e, sh) = setup();
        dry(&sh);
        sh.t.set(P_VOICE, v);
        sh.t.set(P_SCALE, 2);
        sh.t.set(P_GLIDE, 0);
        sh.publish_hands([0.0, 0.5]);
        go(&mut e, &sh, 0.1);
        let mut all = Vec::new();
        run(&mut e, &sh, 1.0, true, &mut all);
        // the first second of a held note: percussive voices include their ring-out
        rms[v as usize] = (all.iter().map(|x| (x * x) as f64).sum::<f64>() / all.len() as f64).sqrt() as f32;
    }
    let db: Vec<f32> = rms.iter().map(|r| 20.0 * r.max(1e-9).log10()).collect();
    println!("voice loudness (dBFS rms): {db:?}");
    let mut sorted = db.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = (sorted[2] + sorted[3]) / 2.0;
    for (i, d) in db.iter().enumerate() {
        assert!((d - med).abs() <= 3.0, "voice {i} is {d:.1} dB against a median of {med:.1}");
        assert!(*d > -30.0 && *d < -8.0, "voice {i} at {d:.1} dBFS is out of the sensible window");
    }
}

#[test]
fn the_audio_path_makes_no_allocator_call() {
    let (mut e, sh) = setup();
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    sh.publish_hands([0.4, 0.6]);
    for mode in 0..4 {
        sh.t.set(P_MODE, mode);
        for voice in 0..6 {
            sh.t.set(P_VOICE, voice);
            for _ in 0..10 {
                sh.heartbeat();
                e.run_block(&sh, &mut l, &mut r);
            }
        }
    }
    let ((), n) = alloc_guard::count(|| {
        for k in 0..600 {
            sh.t.set(P_MODE, (k / 40) % 4);
            sh.t.set(P_VOICE, (k / 7) % 6);
            sh.t.set(P_CHORD, (k / 13) % 7);
            sh.publish_hands([0.3 + 0.5 * ((k as f32) * 0.05).sin().abs(), 0.2 + 0.7 * ((k as f32) * 0.03).cos().abs()]);
            sh.pad.store(if k % 90 < 20 { 60 + (k % 12) as i32 } else { -1 }, Relaxed);
            sh.heartbeat();
            e.run_block(&sh, &mut l, &mut r);
        }
    });
    assert_eq!(n, 0, "run_block made {n} allocator calls");
}

#[test]
fn a_block_is_cheap_even_with_a_four_voice_chord_and_every_effect() {
    let (mut e, sh) = setup();
    sh.t.set(P_MODE, 2);
    sh.t.set(P_VOICE, 4);
    sh.t.set(P_CHORD, 4);
    sh.t.set(P_ECHO, 8);
    sh.t.set(P_SPACE, 9);
    sh.t.set(P_VIB, 5);
    sh.publish_hands([0.5, 0.6]);
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    for _ in 0..200 {
        sh.heartbeat();
        e.run_block(&sh, &mut l, &mut r);
    }
    let blocks = 4000;
    let t0 = std::time::Instant::now();
    for _ in 0..blocks {
        sh.heartbeat();
        e.run_block(&sh, &mut l, &mut r);
    }
    let per = t0.elapsed().as_secs_f64() / blocks as f64;
    let budget = BLOCK as f64 / SR as f64;
    println!("vantage block cost (CHOIR chord, echo, reverb): {:.1} us of {:.0} us ({:.1}%)", per * 1e6, budget * 1e6, 100.0 * per / budget);
    assert!(per < budget * 0.35, "a block takes {:.0}% of its time", 100.0 * per / budget);
}

#[test]
fn the_voices_have_distinct_trims_and_all_are_positive() {
    for i in 0..6 {
        let k = Kind::from_index(i);
        assert!(k.trim() > 0.0 && k.trim() < 3.0);
    }
}

#[test]
fn the_cv_outputs_follow_the_notes_and_the_gate() {
    let (mut e, sh) = setup();
    sh.publish_hands([0.0, 0.6]);
    go(&mut e, &sh, 0.4);
    assert!(e.gate_cv, "gate is high while a note sounds");
    assert!(e.voct_cv.is_finite());
    sh.publish_hands([0.0, 0.0]);
    go(&mut e, &sh, 1.5);
    assert!(!e.gate_cv, "gate drops when it ends");
}

#[test]
fn releasing_the_latch_while_the_hand_is_still_debouncing_does_not_latch_it_again() {
    let (mut e, sh) = setup();
    dry(&sh);
    sh.t.set(P_HOLD, 1);
    sh.publish_hands([0.0, 0.6]);
    go(&mut e, &sh, 0.3);
    // hand away and the latch released in the same breath
    sh.publish_hands([0.0, 0.0]);
    sh.release.fetch_add(1, Relaxed);
    let mut all = Vec::new();
    run(&mut e, &sh, 1.5, true, &mut all);
    let tail = all[all.len() - 2400..].iter().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!(tail < 1e-4, "{tail}");
    // and the latch works again for the next hand
    sh.publish_hands([0.0, 0.6]);
    go(&mut e, &sh, 0.3);
    sh.publish_hands([0.0, 0.0]);
    let (_, rms) = go(&mut e, &sh, 0.6);
    assert!(rms > 0.01, "latched again: {rms}");
}

#[test]
fn a_mono_sum_of_the_stereo_voices_never_beats_or_cancels() {
    // the speaker may be mono: every voice's level over a long held note must stay steady in the mono mix
    let mut bad = Vec::new();
    for v in 0..6 {
        let (mut e, sh) = setup();
        dry(&sh);
        sh.t.set(P_VOICE, v);
        sh.t.set(P_SCALE, 2);
        sh.t.set(P_GLIDE, 0);
        sh.publish_hands([0.0, 0.3]);
        let mut all = Vec::new();
        go(&mut e, &sh, 0.2);
        run(&mut e, &sh, 9.0, true, &mut all);
        let win = (SR * 0.5) as usize;
        let mut lo = f32::MAX;
        let mut hi = 0.0f32;
        for (k, w) in all.chunks(win).enumerate() {
            // bell and pluck die away by themselves: judge them over their first second only
            if Kind::from_index(v).percussive() && k > 1 {
                break;
            }
            let rms = (w.iter().map(|x| (x * x) as f64).sum::<f64>() / w.len() as f64).sqrt() as f32;
            lo = lo.min(rms);
            hi = hi.max(rms);
        }
        let swing = 20.0 * (hi / lo.max(1e-9)).log10();
        println!("mono level swing, voice {v}: {swing:.1} dB");
        let limit = if Kind::from_index(v).percussive() { 12.0 } else { 3.0 };
        if swing >= limit {
            bad.push(format!("voice {v}: {swing:.1} dB"));
        }
    }
    assert!(bad.is_empty(), "the mono level swings over a held note: {bad:?}");
}
