use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

#[test]
fn snare_drum_retriggers_without_host_partition_dependence() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_snare_drum-1.roveapp"),
    )
    .expect("package");
    let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
    assert_eq!(restored.encode(), package.encode());
    let state = restored.launch();
    assert!(resources::native_buffer_bytes(&state) > 0);
    let mut a = registry.instantiate(&state).expect("engine");
    let mut b = registry.instantiate(&state).expect("engine");
    a.prepare(TARGET).expect("prepare");
    b.prepare(TARGET).expect("prepare");
    let mut energy = [0.0; 2];
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let (mut x, mut y) = (l, r);
    for block in 0..64 {
        if block == 0 || block == 32 {
            let note = NoteEvent::On {
                channel: 0,
                key: 60,
                velocity: 127,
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
    assert!(energy.iter().all(|v| v.is_finite() && *v > 0.000001));
}
