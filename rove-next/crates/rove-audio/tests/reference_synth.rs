use rove_audio::reference_synth::ReferenceSynth;
use rove_sdk::{midi::NoteEvent, AudioConfig, Processor};

fn render(rate: u32, block: usize) -> Vec<f32> {
    let mut synth = ReferenceSynth::default();
    synth
        .prepare(AudioConfig {
            sample_rate: rate,
            max_frames: 512,
        })
        .expect("prepare");
    assert!(synth.note(NoteEvent::On {
        channel: 0,
        key: 69,
        velocity: 127,
    }));
    assert!(synth.note(NoteEvent::On {
        channel: 0,
        key: 72,
        velocity: 100,
    }));
    let mut left = vec![0.0; 4096];
    let mut right = left.clone();
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        synth.process(l, r);
    }
    assert_eq!(left, right);
    left
}

#[test]
fn reference_polyphony_sounds_and_is_block_invariant() {
    for rate in [44100, 48000, 96000] {
        let reference = render(rate, 1);
        assert!(reference.iter().any(|v| v.abs() > 0.01));
        assert!(reference.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        for block in [16, 64, 128, 512] {
            assert_eq!(render(rate, block), reference);
        }
    }
}

#[test]
fn note_release_and_gain_changes_are_allocation_free() {
    let mut synth = ReferenceSynth::default();
    synth.prepare(rove_sdk::TARGET).expect("prepare");
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let measured = allocation_counter::measure(|| {
        for key in 48..68 {
            assert!(synth.note(NoteEvent::On {
                channel: 0,
                key,
                velocity: 100,
            }));
        }
        assert!(synth.set_parameter(0, 0.8));
        synth.process(&mut l, &mut r);
        assert!(synth.note(NoteEvent::AllNotesOff { channel: 0 }));
        for _ in 0..20 {
            l.fill(0.0);
            r.fill(0.0);
            synth.process(&mut l, &mut r);
        }
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    l.fill(0.0);
    r.fill(0.0);
    synth.process(&mut l, &mut r);
    assert_eq!(l, [0.0; 128]);
    assert_eq!(r, l);
}
