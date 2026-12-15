use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

#[test]
fn string_and_chip_cartridges_reuse_prepared_voices() {
    let registry = builtins::registry().expect("registry");
    for source in [
        include_str!("../../../cartridges/rove_string_machine-1.roveapp"),
        include_str!("../../../cartridges/rove_chiptune-1.roveapp"),
    ] {
        let package = Cartridge::decode(&registry, source).expect("package");
        let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
        assert_eq!(restored.encode(), package.encode());
        let state = restored.launch();
        assert!(resources::native_buffer_bytes(&state) > 0);
        let mut engine = registry.instantiate(&state).expect("engine");
        engine.prepare(TARGET).expect("prepare");
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        for key in [48, 60, 67, 55, 62, 69] {
            assert!(engine.note(NoteEvent::On {
                channel: 0,
                key,
                velocity: 127,
            }));
            for _ in 0..16 {
                l.fill(0.0);
                r.fill(0.0);
                engine.process(&mut l, &mut r);
                assert!(l.iter().chain(&r).all(|s| s.is_finite()));
            }
            assert!(l.iter().any(|s| s.abs() > 0.0001));
            assert!(r.iter().any(|s| s.abs() > 0.0001));
            assert!(engine.note(NoteEvent::Off { channel: 0, key }));
            for _ in 0..80 {
                l.fill(0.0);
                r.fill(0.0);
                engine.process(&mut l, &mut r);
            }
            l.fill(0.0);
            r.fill(0.0);
            engine.process(&mut l, &mut r);
            assert_eq!(l, [0.0; 128]);
            assert_eq!(r, [0.0; 128]);
        }
    }
}
