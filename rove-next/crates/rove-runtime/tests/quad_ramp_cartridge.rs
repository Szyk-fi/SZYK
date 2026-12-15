use rove_runtime::{audition, author, builtins, cartridge::Cartridge, resources};
use rove_sdk::{signal::Kind, TARGET};

#[test]
fn quad_ramp_cartridge_declares_four_real_cv_outputs_and_auditions() {
    let registry = builtins::registry().expect("registry");
    let source = include_str!("../../../cartridges/rove_quad_ramp-1.roveapp");
    let package = Cartridge::decode(&registry, source).expect("cartridge");
    let encoded = package.encode();
    assert_eq!(
        Cartridge::decode(&registry, &encoded)
            .expect("round trip")
            .encode(),
        encoded
    );
    let caps = resources::capabilities(&package).expect("capabilities");
    assert_eq!(caps.signal_outputs, 4);
    assert_eq!(caps.signal_inputs, 2);
    assert!(!caps.audio_output);
    let state = package.launch();
    let mut processor = registry.instantiate_signal(&state).expect("processor");
    processor.prepare(TARGET).expect("prepare");
    assert!(processor.outputs().iter().all(|p| p.kind == Kind::Cv));
    assert!(processor.set_control(0, 100.0));
    assert!(processor.set_control(2, 0.0));
    let mut output = [0.0; 4];
    processor.tick(&[1.0, 0.0], &mut output);
    for _ in 0..100 {
        processor.tick(&[0.0, 0.0], &mut output);
    }
    assert!(output.iter().all(|v| (0.0..=1.0).contains(v)));
    assert!(output[0] > output[1]);
    let render = audition::render_package(&registry, &package, 60, &[]).expect("audition");
    assert!(render.signal_only);
    assert!(render.waveform.iter().any(|&(_, high)| high > 0.5));
    let report = author::test(&registry, &package).expect("independent test");
    assert_eq!(report.frames, 96_000);
    assert_eq!(report.peak, 0.0);
}
