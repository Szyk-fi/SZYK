use rove_runtime::{author, builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn granular_families_register_roundtrip_and_audition() {
    let registry = builtins::registry().expect("registry");
    for source in [
        include_str!("../../../cartridges/rove_cloud_field-1.roveapp"),
        include_str!("../../../cartridges/rove_grain_scatter-1.roveapp"),
    ] {
        let package = Cartridge::decode(&registry, source).expect("package");
        let encoded = package.encode();
        assert_eq!(
            Cartridge::decode(&registry, &encoded)
                .expect("roundtrip")
                .encode(),
            encoded
        );
        let caps = resources::capabilities(&package).expect("capabilities");
        assert!(caps.audio_input && caps.audio_output);
        assert!(!caps.note_input && !caps.interpreted);
        assert_eq!(caps.controls, 13);
        let mut state = package.launch();
        assert!(resources::native_buffer_bytes(&state) > 1_536_000);
        state.set("mix", 0.0).expect("mix");
        let mut engine = registry.instantiate(&state).expect("engine");
        engine.prepare(TARGET).expect("prepare");
        let (mut l, mut r) = ([0.2; 128], [-0.3; 128]);
        engine.process(&mut l, &mut r);
        assert_eq!(l, [0.2; 128]);
        assert_eq!(r, [-0.3; 128]);
        assert_eq!(
            author::test(&registry, &package).expect("audition").frames,
            96_000
        );
    }
}
