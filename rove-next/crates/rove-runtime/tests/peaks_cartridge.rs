use rove_runtime::{author, builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn dual_motion_has_independent_cv_and_reset_inputs() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_dual_motion-1.roveapp"),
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
    assert_eq!(caps.signal_inputs, 2);
    assert_eq!(caps.signal_outputs, 2);
    assert_eq!(caps.controls, 10);
    let state = package.launch();
    let mut a = registry.instantiate_signal(&state).expect("engine");
    let mut b = registry.instantiate_signal(&state).expect("engine");
    for engine in [&mut a, &mut b] {
        engine.prepare(TARGET).expect("prepare");
    }
    let mut x = [0.0; 2];
    let mut y = [0.0; 2];
    for _ in 0..64 {
        a.tick(&[0.0; 2], &mut x);
        b.tick(&[0.0; 2], &mut y);
        assert_eq!(x, y);
    }
    a.tick(&[1.0, 0.0], &mut x);
    b.tick(&[0.0; 2], &mut y);
    assert_ne!(x[0], y[0]);
    assert_eq!(x[1], y[1]);
    assert!(a.set_control(4, 0.0));
    a.tick(&[0.0; 2], &mut x);
    assert_eq!(x[0], 0.0);
    let report = author::test(&registry, &package).expect("audition");
    assert!(report.signal_only);
    assert_eq!(report.frames, 96_000);
}
