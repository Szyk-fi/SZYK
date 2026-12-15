use rove_dsp::{
    msfa::{sysex, unpack},
    plaits::{six_op::banks::{Bank, BankVoice}, virtual_analog::Parameters},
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
                voice.render(p, true, block == 0, 0.8, &mut l, &mut r).expect("render");
                assert_eq!(l, r);
                assert!(l.iter().all(|v| v.is_finite()));
                energy += l.iter().map(|v| v * v).sum::<f32>();
            }
            assert_eq!(voice.selected(), Some(index as u16));
            assert!(energy > 0.0 && energy.is_finite());
            p.harmonics = 1.0 - p.harmonics;
            voice.render(p, true, false, 0.8, &mut l, &mut r).expect("held");
            assert_eq!(voice.selected(), Some(index as u16));
            voice.render(p, false, false, 0.8, &mut l, &mut r).expect("release");
        }
        assert!(bank.patch(32).is_err());
    }
}
