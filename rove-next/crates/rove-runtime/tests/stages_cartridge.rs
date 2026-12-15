use rove_runtime::{author, builtins, cartridge::Cartridge, resources};
use rove_sdk::{signal::Kind, TARGET};

#[test]
fn segment_lab_has_real_cv_and_completion_ports() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_segment_lab-1.roveapp"),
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
    assert_eq!(caps.signal_outputs, 4);
    assert_eq!(caps.controls, 27);
    let state = package.launch();
    let mut engine = registry.instantiate_signal(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    assert_eq!(engine.outputs()[3].kind, Kind::Trigger);
    assert!(engine.set_control(0, 1.0));
    assert!(engine.set_control(2, 0.0));
    assert!(engine.set_control(4, 0.001));
    let mut out = [0.0; 4];
    engine.tick(&[1.0, 0.0], &mut out);
    assert!(out[0] > 0.0 && out[0] < 1.0);
    let mut completes = 0;
    for _ in 0..128 {
        engine.tick(&[0.0, 0.0], &mut out);
        completes += u32::from(out[3] == 1.0);
    }
    assert_eq!(completes, 1);
    engine.tick(&[0.0, 1.0], &mut out);
    assert_eq!(out, [0.0; 4]);
    let report = author::test(&registry, &package).expect("audition");
    assert!(report.signal_only);
    assert_eq!(report.frames, 96_000);
}
