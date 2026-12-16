use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn ladder_native_roundtrip_partition_and_stereo_isolation() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_ladder_lab-1.roveapp"),
    )
    .expect("package");
    let encoded = package.encode();
    assert_eq!(
        Cartridge::decode(&registry, &encoded)
            .expect("roundtrip")
            .encode(),
        encoded
    );
    let caps = resources::capabilities(&package).expect("caps");
    assert!(caps.audio_input && caps.audio_output);
    assert_eq!(caps.controls, 6);
    let state = package.launch();
    assert!(resources::native_buffer_bytes(&state) > 0);
    let mut a = registry.instantiate(&state).expect("engine");
    let mut b = registry.instantiate(&state).expect("engine");
    for effect in [&mut a, &mut b] {
        effect.prepare(TARGET).expect("prepare");
        assert!(effect.set_parameter(0, 4000.0));
    }
    let (mut l, mut r) = ([0.5; 128], [0.0; 128]);
    let (mut x, mut y) = (l, r);
    a.process(&mut l, &mut r);
    for (left, right) in x
        .as_chunks_mut::<32>()
        .0
        .iter_mut()
        .zip(y.as_chunks_mut::<32>().0)
    {
        b.process(left, right);
    }
    assert_eq!(l, x);
    assert_eq!(r, y);
    assert_eq!(r, [0.0; 128]);
    assert_ne!(l, [0.5; 128]);
}
