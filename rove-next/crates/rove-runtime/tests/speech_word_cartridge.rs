use rove_runtime::{author, builtins, cartridge::Cartridge, preset, speech_word};
use rove_sdk::{midi::NoteEvent, TARGET};

fn packet() -> Vec<u8> {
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
fn speech_word_cartridge_roundtrips_and_renders_in_isolation() {
    let registry = builtins::registry().expect("registry");
    let bank = speech_word::encode(&packet()).expect("word");
    assert_eq!(speech_word::decode(&bank).expect("decode"), packet());
    let source = format!(
        "ROVE-AUTHOR 1\nid word_test\nrelease 1\ntitle Word Test\nicon synth\nengine plaits_speech\ndefault harmonics=0.75\ndefault morph=0.2\nbank\n{bank}"
    );
    let package = author::compile(&registry, &source).expect("compile");
    let text = package.encode();
    assert!(text.starts_with("ROVE-CARTRIDGE 6\n"));
    assert!(text.contains("\nmode speech-word\n"));
    let restored = Cartridge::decode(&registry, &text).expect("cartridge");
    assert_eq!(restored.encode(), text);
    let encoded = preset::encode(&restored.launch());
    assert!(encoded.starts_with("ROVE-PRESET 5\n"));
    let state = preset::decode(&registry, &encoded).expect("preset");
    assert_eq!(state.bank_source(), Some(bank.as_str()));
    assert!(
        Cartridge::decode(&registry, &text.replace("mode speech-word", "mode sample")).is_err()
    );
    assert!(preset::decode(
        &registry,
        &encoded.replace("ROVE-PRESET 5", "ROVE-PRESET 4")
    )
    .is_err());
    assert!(registry
        .defaults("plaits_six_bass")
        .and_then(|state| state.with_bank(&bank))
        .is_err());
    assert!(speech_word::encode(&[15]).is_none());
    let mut synth = registry.instantiate(&state).expect("factory");
    synth.prepare(TARGET).expect("prepare");
    assert!(synth.note(NoteEvent::On {
        channel: 0,
        key: 60,
        velocity: 127,
    }));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let mut energy = 0.0;
    for _ in 0..TARGET.sample_rate.div_ceil(128) {
        l.fill(0.0);
        r.fill(0.0);
        synth.process(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        energy += l.iter().map(|s| s * s).sum::<f32>();
    }
    assert!(energy > 0.0 && energy.is_finite());
    assert_eq!(l, [0.0; 128]);
    author::test(&registry, &restored).expect("isolated audition");
}

#[test]
fn phrase_cartridge_roundtrips_with_its_own_version_and_asset_identity() {
    let registry = builtins::registry().expect("registry");
    let a = packet();
    let phrase = speech_word::encode_phrase(&[(&a, 8), (&a, 0)]).expect("phrase");
    let bytes = speech_word::decode_phrase(&phrase).expect("decode");
    assert_eq!(bytes.first(), Some(&2));
    assert!(speech_word::decode(&phrase).is_none());
    assert!(speech_word::encode_phrase(&[(&a, 1)]).is_none());
    assert!(speech_word::encode_phrase(&[(a.as_slice(), 0); 17]).is_none());
    let source = format!(
        "ROVE-AUTHOR 1\nid phrase_test\nrelease 1\ntitle Phrase Test\nicon synth\nengine plaits_speech\ndefault harmonics=0.75\ndefault morph=0.2\nbank\n{phrase}"
    );
    let package = author::compile(&registry, &source).expect("compile");
    let text = package.encode();
    assert!(text.starts_with("ROVE-CARTRIDGE 8\n"));
    assert!(text.contains("\nmode speech-phrase\n"));
    let restored = Cartridge::decode(&registry, &text).expect("restore");
    assert_eq!(restored.encode(), text);
    let state = restored.launch();
    let saved = preset::encode(&state);
    assert!(saved.starts_with("ROVE-PRESET 7\n"));
    let decoded = preset::decode(&registry, &saved).expect("preset");
    assert_eq!(decoded.bank_source(), Some(phrase.as_str()));
    assert!(preset::decode(&registry, &saved.replace("ROVE-PRESET 7", "ROVE-PRESET 5")).is_err());
    let downgraded = text
        .replace("ROVE-CARTRIDGE 8", "ROVE-CARTRIDGE 6")
        .replace("mode speech-phrase", "mode speech-word");
    assert!(Cartridge::decode(&registry, &downgraded).is_err());
    assert!(registry
        .defaults("plaits_wavetable")
        .and_then(|s| s.with_bank(&phrase))
        .is_err());
    let report = author::test(&registry, &restored).expect("isolated audition");
    assert!(report.peak > 0.0);
}
