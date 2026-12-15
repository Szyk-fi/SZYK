use rove_runtime::{author, builtins, cartridge::Cartridge, fm_bank, preset};
use rove_sdk::{midi::NoteEvent, TARGET};

fn packet() -> [u8; 4104] {
    let mut packet = [0; 4104];
    let (header, rest) = packet.split_at_mut(6);
    header.copy_from_slice(&[0xf0, 0x43, 0, 9, 0x20, 0]);
    let (data, trailer) = rest.split_at_mut(4096);
    for voice in data.as_chunks_mut::<128>().0 {
        let (ops, global) = voice.split_at_mut(102);
        for op in ops.as_chunks_mut::<17>().0 {
            op.copy_from_slice(&[99, 99, 99, 30, 99, 99, 99, 0, 48, 0, 0, 0, 56, 0, 90, 2, 0]);
        }
        global.copy_from_slice(&[
            99, 99, 99, 99, 50, 50, 50, 50, 31, 8, 0, 0, 0, 0, 0, 24, 82, 79, 86, 69, 32, 84, 69,
            83, 84, 32,
        ]);
    }
    let sum: u32 = data.iter().map(|&b| u32::from(b)).sum();
    trailer.copy_from_slice(&[((128 - (sum & 127)) & 127) as u8, 0xf7]);
    packet
}

#[test]
fn fm_bank_compiles_roundtrips_and_instantiates_without_media_access() {
    let registry = builtins::registry().expect("registry");
    let bank = fm_bank::encode(&packet()).expect("bank");
    assert_eq!(fm_bank::decode(&bank).expect("decode"), packet());
    let source = format!(
        "ROVE-AUTHOR 1\nid fm_test\nrelease 1\ntitle FM Test\nicon synth\nengine plaits_six_bass\ndefault harmonics=0.015\nbank\n{bank}"
    );
    let package = author::compile(&registry, &source).expect("compile");
    let text = package.encode();
    assert!(text.starts_with("ROVE-CARTRIDGE 5\n"));
    assert!(text.contains("\nmode fm-bank\n"));
    let restored = Cartridge::decode(&registry, &text).expect("cartridge");
    assert_eq!(restored.encode(), text);
    let state = restored.launch();
    let encoded = preset::encode(&state);
    assert!(encoded.starts_with("ROVE-PRESET 4\n"));
    let decoded = preset::decode(&registry, &encoded).expect("preset");
    assert_eq!(decoded.bank_source(), Some(bank.as_str()));
    assert!(Cartridge::decode(&registry, &text.replace("mode fm-bank", "mode sample")).is_err());
    assert!(preset::decode(
        &registry,
        &encoded.replace("ROVE-PRESET 4", "ROVE-PRESET 3")
    )
    .is_err());
    assert!(registry
        .defaults("plaits_va")
        .and_then(|state| state.with_bank(&bank))
        .is_err());
    let mut corrupted = packet();
    let checksum = corrupted.len() - 2;
    corrupted[checksum] ^= 1;
    assert!(fm_bank::encode(&corrupted).is_none());
    let mut processor = registry.instantiate(&decoded).expect("factory");
    processor.prepare(TARGET).expect("prepare");
    assert!(processor.note(NoteEvent::On {
        channel: 0,
        key: 60,
        velocity: 127,
    }));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let mut peak = 0.0_f32;
    for _ in 0..80 {
        l.fill(0.0);
        r.fill(0.0);
        processor.process(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        peak = l.iter().fold(peak, |p, s| p.max(s.abs()));
    }
    assert!(peak > 0.0001);
    author::test(&registry, &restored).expect("isolated audition");
}
