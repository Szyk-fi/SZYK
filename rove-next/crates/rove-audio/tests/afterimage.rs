use rove_audio::afterimage::*;
use rove_sdk::{AudioConfig, Processor};

const CONFIG: AudioConfig = AudioConfig {
    sample_rate: 8000,
    max_frames: 128,
};

fn set(effect: &mut Afterimage, id: usize, value: f32) {
    assert!(effect.set_parameter(id as u32, value));
}

fn prepared(settings: &[(usize, f32)]) -> Afterimage {
    let mut fx = Afterimage::default();
    for &(id, value) in settings {
        set(&mut fx, id, value);
    }
    fx.prepare(CONFIG).expect("prepare");
    fx
}

fn input(i: usize) -> f32 {
    let t = i as f32 / CONFIG.sample_rate as f32;
    (0.25 * (t * 440.0 * std::f32::consts::TAU).sin()
        + 0.13 * (t * 659.0 * std::f32::consts::TAU).sin())
        * if i % 2000 < 1000 { 1.0 } else { 0.2 }
}

fn run(effect: &mut Afterimage, count: usize, block: usize) -> Vec<[f32; 2]> {
    let mut output = Vec::new();
    for start in (0..count).step_by(block) {
        let n = block.min(count - start);
        let mut l = [0.0; 128];
        let mut r = l;
        for (i, (left, right)) in l[..n].iter_mut().zip(&mut r[..n]).enumerate() {
            *left = input(start + i);
            *right = input(start + i + 19);
        }
        effect.process(&mut l[..n], &mut r[..n]);
        output.extend(l[..n].iter().zip(&r[..n]).map(|(&l, &r)| [l, r]));
    }
    output
}

#[test]
fn all_44_scene_variations_generate_distinct_finite_wet_audio() {
    let mut signatures = std::collections::BTreeSet::new();
    for scene in 0..NAMES.len() {
        for variant in 0..COLORS.len() {
            let mut effect = prepared(&[
                (SCENE, scene as f32),
                (COLOR, variant as f32),
                (MIX, 1.0),
                (BPM, 160.0),
                (DIVISION, 3.0),
            ]);
            let output = run(&mut effect, 24_000, 128);
            assert!(output
                .iter()
                .flatten()
                .all(|v| v.is_finite() && v.abs() <= 1.0));
            assert!(
                output.iter().flatten().any(|v| v.abs() > 0.001),
                "scene {scene}, variant {variant}"
            );
            let signature = output.iter().flatten().fold(0_u64, |hash, v| {
                hash.rotate_left(5) ^ u64::from(v.to_bits())
            });
            assert!(
                signatures.insert(signature),
                "duplicate render: {scene}/{variant}"
            );
        }
    }
}

#[test]
fn partition_invariance_and_parameter_rejection() {
    let mut a = prepared(&[(SCENE, 6.0), (COLOR, 3.0), (MIX, 1.0)]);
    let mut b = prepared(&[(SCENE, 6.0), (COLOR, 3.0), (MIX, 1.0)]);
    assert!(!a.set_parameter(SCENE as u32, f32::NAN));
    assert!(!a.set_parameter(u32::MAX, 0.0));
    assert!(!a.set_parameter(BPM as u32, 0.0));
    assert_eq!(run(&mut a, 16_000, 128), run(&mut b, 16_000, 17));
}

#[test]
fn loop_record_layer_undo_pause_resume_and_erase() {
    let mut effect = prepared(&[(MIX, 0.0), (LOOP_ENABLE, 1.0), (LOOP_LEVEL, 1.0)]);
    set(&mut effect, LOOP_COMMAND, 1.0);
    for _ in 0..8 {
        effect.process(&mut [0.2; 128], &mut [-0.2; 128]);
    }
    assert_eq!(effect.phrase_frames(), 1024);
    set(&mut effect, LOOP_COMMAND, 2.0);
    assert_eq!(effect.phrase_state(), PhraseState::Playing);
    set(&mut effect, LOOP_COMMAND, 3.0);
    assert_eq!(effect.phrase_state(), PhraseState::Overdub);
    for _ in 0..8 {
        effect.process(&mut [0.1; 128], &mut [-0.1; 128]);
    }
    set(&mut effect, LOOP_COMMAND, 2.0);
    let mut l = [0.0; 128];
    let mut r = l;
    effect.process(&mut l, &mut r);
    assert!(l.iter().any(|v| *v > 0.28));
    set(&mut effect, LOOP_COMMAND, 5.0);
    l.fill(0.0);
    r.fill(0.0);
    effect.process(&mut l, &mut r);
    assert!(l.iter().all(|v| *v <= 0.20001));
    assert!(l.iter().any(|v| *v > 0.15));
    set(&mut effect, LOOP_COMMAND, 4.0);
    assert_eq!(effect.phrase_state(), PhraseState::Stopped);
    set(&mut effect, LOOP_COMMAND, 2.0);
    assert_eq!(effect.phrase_state(), PhraseState::Playing);
    set(&mut effect, LOOP_COMMAND, 6.0);
    assert_eq!(effect.phrase_frames(), 0);
    assert_eq!(effect.phrase_state(), PhraseState::Empty);
}

#[test]
fn beat_trim_burst_and_reverse() {
    let mut effect = prepared(&[
        (MIX, 0.0),
        (LOOP_ENABLE, 1.0),
        (QUANTIZE, 1.0),
        (LOOP_BURST, 1.0),
    ]);
    set(&mut effect, LOOP_COMMAND, 1.0);
    for _ in 0..48 {
        effect.process(&mut [0.2; 128], &mut [-0.2; 128]);
    }
    set(&mut effect, LOOP_COMMAND, 2.0);
    assert_eq!(effect.phrase_state(), PhraseState::Recording);
    for _ in 0..15 {
        effect.process(&mut [0.2; 128], &mut [-0.2; 128]);
    }
    assert_eq!(effect.phrase_frames(), 8000);
    set(&mut effect, LOOP_COMMAND, 3.0);
    assert_eq!(effect.phrase_state(), PhraseState::Playing);
    set(&mut effect, LOOP_REVERSE, 1.0);
    set(&mut effect, SPEED_MODE, 1.0);
    set(&mut effect, STEPPED_SPEED, 4.0);
    let mut l = [0.0; 128];
    let mut r = l;
    effect.process(&mut l, &mut r);
    assert!(l.iter().any(|v| *v > 0.03));
}

#[test]
fn hold_and_callback_recording_do_not_allocate_or_free() {
    let mut effect = prepared(&[(SCENE, 3.0), (MIX, 1.0)]);
    let _ = run(&mut effect, 24_000, 128);
    set(&mut effect, HOLD, 1.0);
    let mut nonzero = false;
    let measured = allocation_counter::measure(|| {
        for _ in 0..128 {
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            effect.process(&mut l, &mut r);
            nonzero |= l.iter().any(|v| v.abs() > 0.001);
        }
        set(&mut effect, HOLD, 0.0);
        set(&mut effect, LOOP_ENABLE, 1.0);
        set(&mut effect, LOOP_COMMAND, 1.0);
        for _ in 0..16 {
            effect.process(&mut [0.1; 128], &mut [0.1; 128]);
        }
        set(&mut effect, LOOP_COMMAND, 2.0);
        set(&mut effect, LOOP_COMMAND, 3.0);
        effect.process(&mut [0.1; 128], &mut [0.1; 128]);
        set(&mut effect, LOOP_COMMAND, 5.0);
        set(&mut effect, LOOP_COMMAND, 6.0);
    });
    assert!(nonzero);
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    assert_eq!(measured.bytes_total, 0);
    assert_eq!(measured.bytes_current, 0);
}

#[test]
fn dry_mix_and_hard_bypass_pass_stereo() {
    for settings in [
        [(MIX, 0.0), (BYPASS, 0.0), (TRAILS, 0.0)],
        [(MIX, 1.0), (BYPASS, 1.0), (TRAILS, 0.0)],
    ] {
        let mut effect = prepared(&settings);
        let (mut l, mut r) = ([0.2; 128], [-0.1; 128]);
        effect.process(&mut l, &mut r);
        assert_eq!(l, [0.2; 128]);
        assert_eq!(r, [-0.1; 128]);
    }
}

#[test]
fn completed_phrase_exports_stereo_and_validates_import_before_mutation() {
    let mut fx = prepared(&[(MIX, 0.0), (LOOP_ENABLE, 1.0)]);
    set(&mut fx, LOOP_COMMAND, 1.0);
    fx.process(&mut [0.25; 128], &mut [-0.5; 128]);
    assert!(fx.export_phrase().is_none());
    set(&mut fx, LOOP_COMMAND, 2.0);
    let saved = fx.export_phrase().expect("completed");
    assert_eq!(saved.frames, vec![[0.25, -0.5]; 128]);
    let mut invalid = saved.clone();
    invalid.frames[0][0] = f32::NAN;
    assert!(!fx.import_phrase(&invalid));
    assert_eq!(fx.export_phrase().expect("unchanged"), saved);
    set(&mut fx, LOOP_COMMAND, 6.0);
    assert!(fx.import_phrase(&saved));
    assert_eq!(fx.phrase_state(), PhraseState::Stopped);
    assert_eq!(fx.export_phrase().expect("restored"), saved);
}

#[test]
fn reverse_taps_and_loop_only_are_audibly_distinct() {
    let mut forward = prepared(&[(SCENE, 9.0), (MIX, 1.0)]);
    let mut reverse = prepared(&[(SCENE, 9.0), (MIX, 1.0), (REVERSE, 1.0)]);
    let a = run(&mut forward, 24_000, 128);
    let b = run(&mut reverse, 24_000, 128);
    assert_ne!(a, b);
    assert!(b.iter().flatten().any(|v| v.abs() > 0.01));
    assert!(b.iter().flatten().all(|v| v.is_finite()));
    let mut only = prepared(&[(MIX, 1.0), (SPACE, 1.0), (LOOP_ONLY, 1.0)]);
    let (mut l, mut r) = ([0.25; 128], [-0.5; 128]);
    only.process(&mut l, &mut r);
    assert_eq!(l, [0.25; 128]);
    assert_eq!(r, [-0.5; 128]);
}
