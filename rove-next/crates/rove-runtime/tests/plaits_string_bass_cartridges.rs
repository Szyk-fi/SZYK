use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

#[test]
fn string_and_bass_cartridges_render_retrigger_and_recycle() {
    let registry = builtins::registry().expect("registry");
    for source in [
        include_str!("../../../cartridges/rove_string_resonator-1.roveapp"),
        include_str!("../../../cartridges/rove_bass_drum-1.roveapp"),
    ] {
        let package = Cartridge::decode(&registry, source).expect("package");
        let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
        assert_eq!(restored.encode(), package.encode());
        let state = restored.launch();
        assert!(resources::native_buffer_bytes(&state) > 0);
        let mut a = registry.instantiate(&state).expect("engine");
        let mut b = registry.instantiate(&state).expect("engine");
        a.prepare(TARGET).expect("prepare");
        b.prepare(TARGET).expect("prepare");
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        let (mut x, mut y) = (l, r);
        let mut energy = [0.0; 2];
        for block in 0..256 {
            if block == 0 || block == 32 || block == 160 {
                let note = NoteEvent::On {
                    channel: 0,
                    key: 36,
                    velocity: 127,
                };
                assert!(a.note(note));
                assert!(b.note(note));
            }
            if block == 64 {
                let note = NoteEvent::Off {
                    channel: 0,
                    key: 36,
                };
                assert!(a.note(note));
                assert!(b.note(note));
            }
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
            energy[0] += l.iter().map(|s| s * s).sum::<f32>();
            energy[1] += r.iter().map(|s| s * s).sum::<f32>();
        }
        assert!(energy.iter().all(|e| e.is_finite() && *e > 0.000001));
    }
}
