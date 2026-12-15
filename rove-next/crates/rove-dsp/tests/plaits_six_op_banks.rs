use rove_dsp::{
    msfa::{sysex, unpack},
    plaits::{
        six_op::banks::{Bank, BankVoice},
        virtual_analog::Parameters,
    },
};

#[test]
fn every_starter_patch_roundtrips_and_renders() {
    for bank in [Bank::Bass, Bank::Keys, Bank::Texture] {
        for index in 0..32 {
            let patch = bank.patch(index).expect("patch");
            let packed = sysex::pack(&patch).expect("pack");
            assert_eq!(unpack(&packed).expect("decode"), patch);
            assert_eq!(patch.bytes()[134], index as u8);
            let mut voice = BankVoice::new(bank, 48_000).expect("voice");
            let mut p = Parameters {
                note: 60.0,
                harmonics: (index as f32 + 0.5) / (32.0 * 1.02),
                timbre: 0.5,
                morph: 0.5,
            };
            let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
            let mut energy = 0.0;
            for block in 0..256 {
                voice
                    .render(p, true, block == 0, 0.8, &mut l, &mut r)
                    .expect("render");
                assert_eq!(l, r);
                assert!(l.iter().all(|v| v.is_finite()));
                energy += l.iter().map(|v| v * v).sum::<f32>();
            }
            assert_eq!(voice.selected(), Some(index as u16));
            assert!(energy > 0.0 && energy.is_finite());
            p.harmonics = 1.0 - p.harmonics;
            voice
                .render(p, true, false, 0.8, &mut l, &mut r)
                .expect("held");
            assert_eq!(voice.selected(), Some(index as u16));
            voice
                .render(p, false, false, 0.8, &mut l, &mut r)
                .expect("release");
        }
        assert!(bank.patch(32).is_err());
    }
}

#[test]
fn imported_bank_is_transactional_and_survives_voice_reset() {
    let mut patches = [Bank::Texture.patch(0).expect("patch"); 32];
    for (index, patch) in patches.iter_mut().enumerate() {
        *patch = Bank::Texture.patch(31 - index).expect("patch");
    }
    let packet = sysex::encode_bank(&patches, 0).expect("encode");
    let mut voice = BankVoice::new(Bank::Bass, 48_000).expect("voice");
    voice.import_bank(&packet).expect("import");
    for (index, patch) in patches.iter().enumerate() {
        assert_eq!(voice.patch_at(index), Some(patch));
    }
    assert!(voice.patch_at(32).is_none());
    let p = Parameters {
        note: 60.0,
        harmonics: 0.015,
        timbre: 0.5,
        morph: 0.5,
    };
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    voice
        .render(p, true, true, 0.8, &mut l, &mut r)
        .expect("note");
    assert_eq!(voice.selected(), Some(0));
    let mut corrupted = packet;
    let checksum = corrupted.len() - 2;
    corrupted[checksum] ^= 1;
    assert!(voice.import_bank(&corrupted).is_err());
    assert_eq!(voice.selected(), Some(0));
    assert_eq!(voice.patch_at(0), patches.first());
    assert!(voice.reset(44_100).is_none());
    assert_eq!(voice.selected(), Some(0));
    voice.reset(48_000).expect("reset");
    assert_eq!(voice.selected(), None);
    assert_eq!(voice.patch_at(0), patches.first());
    voice
        .render(p, true, true, 0.8, &mut l, &mut r)
        .expect("reassigned note");
    assert_eq!(voice.selected(), Some(0));
    assert!(l.iter().chain(&r).all(|v| v.is_finite()));
}
