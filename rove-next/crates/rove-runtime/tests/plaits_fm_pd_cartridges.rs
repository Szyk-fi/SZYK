use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

#[test]
fn plaits_cartridges_have_independent_partition_invariant_processors() {
    let registry = builtins::registry().expect("registry");
    for text in [
        include_str!("../../../cartridges/rove_feedback_fm-1.roveapp"),
        include_str!("../../../cartridges/rove_phase_warp-1.roveapp"),
        include_str!("../../../cartridges/rove_wavefold-1.roveapp"),
        include_str!("../../../cartridges/rove_partials-1.roveapp"),
    ] {
        let package = Cartridge::decode(&registry, text).expect("package");
        let canonical = package.encode();
        let restored = Cartridge::decode(&registry, &canonical).expect("roundtrip");
        assert_eq!(restored.encode(), canonical);
        let caps = resources::capabilities(&restored).expect("capabilities");
        assert!(caps.note_input && caps.audio_output);
        assert_eq!(caps.controls, 4);
        let state = restored.launch();
        assert!(resources::native_buffer_bytes(&state) > 0);
        let mut a = registry.instantiate(&state).expect("engine");
        let mut b = registry.instantiate(&state).expect("engine");
        for engine in [&mut a, &mut b] {
            engine.prepare(TARGET).expect("prepare");
            assert!(engine.note(NoteEvent::On {
                channel: 0,
                key: 60,
                velocity: 127,
            }));
            assert!(engine.set_modulation(2, 0.3));
        }
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        let (mut x, mut y) = ([0.0; 128], [0.0; 128]);
        for _ in 0..8 {
            l.fill(0.0);
            r.fill(0.0);
            x.fill(0.0);
            y.fill(0.0);
            a.process(&mut l, &mut r);
            for (x, y) in x.chunks_mut(17).zip(y.chunks_mut(17)) {
                b.process(x, y);
            }
            assert_eq!((l, r), (x, y));
            assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        }
        assert!(l.iter().any(|s| s.abs() > 0.0001));
        assert!(r.iter().any(|s| s.abs() > 0.0001));
    }
}
