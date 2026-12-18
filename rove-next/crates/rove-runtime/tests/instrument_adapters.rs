use rove_audio::instrument_adapter::InstrumentKind;
use rove_runtime::{builtins, resources};
use rove_sdk::{midi::NoteEvent, AudioConfig};

#[test]
fn instrument_cartridges_prepare_render_and_release() {
    let registry = builtins::registry().expect("registry");
    for &kind in InstrumentKind::ALL {
        let state = registry.defaults(kind.id()).expect("state");
        assert!(resources::native_buffer_bytes(&state) > 0);
        let mut a = registry.instantiate(&state).expect("a");
        let mut b = registry.instantiate(&state).expect("b");
        for rate in [8000, 48000, 192000] {
            let config = AudioConfig {
                sample_rate: rate,
                max_frames: 128,
            };
            a.prepare(config).expect("prepare");
            b.prepare(config).expect("prepare");
            let mut l = [0.0; 128];
            let mut r = l;
            a.process(&mut l, &mut r);
            assert_eq!((l, r), ([0.0; 128], [0.0; 128]));
            let note = NoteEvent::On {
                channel: 0,
                key: 57,
                velocity: 127,
            };
            assert!(a.note(note));
            assert!(b.note(note));
            let mut energy = 0.0_f64;
            for _ in 0..128 {
                let (mut al, mut ar, mut bl, mut br) =
                    ([0.0; 128], [0.0; 128], [0.0; 128], [0.0; 128]);
                a.process(&mut al, &mut ar);
                for (left, right) in bl.chunks_mut(7).zip(br.chunks_mut(7)) {
                    b.process(left, right);
                }
                assert_eq!((al, ar), (bl, br), "{}", kind.id());
                assert!(al.iter().chain(&ar).all(|x| x.is_finite()));
                energy += al
                    .iter()
                    .chain(&ar)
                    .map(|x| f64::from(*x).powi(2))
                    .sum::<f64>();
            }
            assert!(energy > 0.000001, "{} at {rate}", kind.id());
            assert!(a.note(NoteEvent::AllNotesOff { channel: 0 }));
            for _ in 0..32 {
                let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
                a.process(&mut l, &mut r);
            }
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            a.process(&mut l, &mut r);
            assert_eq!((l, r), ([0.0; 128], [0.0; 128]), "{}", kind.id());
        }
    }
}
