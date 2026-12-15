use allocation_counter::measure;
use rove_audio::plaits_va::{Instrument, Model, HARMONICS};
use rove_dsp::{msfa::sysex, plaits::six_op::banks::Bank};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

fn speech_packet() -> Vec<u8> {
    let mut bits = Vec::new();
    let mut write = |value: u8, width: usize| {
        for i in (0..width).rev() {
            bits.push((value >> i) & 1);
        }
    };
    for _ in 0..8 {
        write(12, 4);
        write(1, 1);
        write(32, 6);
    }
    write(15, 4);
    let mut packet = vec![0; bits.len().div_ceil(8)];
    for (i, bit) in bits.into_iter().enumerate() {
        packet[i / 8] |= bit << (i % 8);
    }
    packet
}

#[test]
fn prepared_assets_do_not_allocate_in_note_or_audio_processing() {
    let wave: Vec<u8> = (0..8192)
        .map(|i| if i % 128 < 64 { 96 } else { (-96_i8) as u8 })
        .collect();
    let terrain: Vec<u8> = (0..4096)
        .map(|i| (((i % 64) as i8 - 32) * 2) as u8)
        .collect();
    let speech = speech_packet();
    let patch = Bank::Keys.patch(0).expect("patch");
    let fm = sysex::encode_bank(&[patch; 32], 0).expect("bank");
    for model in [
        Model::Wavetable,
        Model::WaveTerrain,
        Model::Speech,
        Model::SixOpKeys,
    ] {
        let mut instrument = Instrument::with_model(model);
        assert!(match model {
            Model::Wavetable => instrument.set_wavetable(&wave),
            Model::WaveTerrain => instrument.set_terrain(&terrain),
            Model::Speech => instrument.set_speech_word(&speech),
            Model::SixOpKeys => instrument.set_fm_bank(&fm),
            _ => false,
        });
        instrument.prepare(TARGET).expect("prepare");
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        // Prime the thread-local allocation counter outside the measurement.
        let _ = measure(|| {});
        let allocations = measure(|| {
            for _ in 0..4 {
                assert!(instrument.note(NoteEvent::On {
                    channel: 0,
                    key: 60,
                    velocity: 127,
                }));
                assert!(instrument.set_parameter(HARMONICS, 0.6));
                for _ in 0..128 {
                    l.fill(0.0);
                    r.fill(0.0);
                    instrument.process(&mut l, &mut r);
                    assert!(l.iter().chain(&r).all(|s| s.is_finite()));
                }
                assert!(instrument.note(NoteEvent::Off {
                    channel: 0,
                    key: 60
                }));
                for _ in 0..128 {
                    l.fill(0.0);
                    r.fill(0.0);
                    instrument.process(&mut l, &mut r);
                }
            }
        });
        assert_eq!(allocations.count_total, 0, "allocation in {model:?}");
        assert_eq!(allocations.bytes_total, 0, "allocated bytes in {model:?}");
    }
}

#[test]
fn prepared_phrase_retriggers_without_allocating_or_redecoding() {
    let word = speech_packet();
    let mut phrase = vec![2];
    for gap in [4, 0] {
        phrase.push(gap);
        phrase.extend_from_slice(&(word.len() as u16).to_le_bytes());
        phrase.extend_from_slice(&word);
    }
    let mut instrument = Instrument::with_model(Model::Speech);
    assert!(instrument.set_speech_phrase(&phrase));
    assert!(!instrument.set_speech_phrase(&phrase[..phrase.len() - 1]));
    instrument.prepare(TARGET).expect("prepare");
    assert!(!instrument.set_speech_phrase(&phrase));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let _ = measure(|| {});
    let allocations = measure(|| {
        for _ in 0..2 {
            assert!(instrument.note(NoteEvent::On {
                channel: 0,
                key: 60,
                velocity: 127,
            }));
            let mut energy = 0.0;
            for _ in 0..TARGET.sample_rate.div_ceil(128) {
                l.fill(0.0);
                r.fill(0.0);
                instrument.process(&mut l, &mut r);
                energy += l.iter().map(|s| s * s).sum::<f32>();
            }
            assert!(energy > 0.0 && energy.is_finite());
            assert_eq!(instrument.active_voices(), 0);
        }
    });
    assert_eq!(allocations.count_total, 0);
    assert_eq!(allocations.bytes_total, 0);
}
