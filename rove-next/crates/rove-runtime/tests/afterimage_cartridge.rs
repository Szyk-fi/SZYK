use rove_audio::afterimage::{self, BOUNDS};
use rove_runtime::{afterimage_midi, author, builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn effect_registration_package_roundtrip_and_memory_contract() {
    let registry = builtins::registry().expect("registry");
    let source = include_str!("../../../cartridges/rove_afterimage-1.roveapp");
    let package = Cartridge::decode(&registry, source).expect("package");
    let canonical = package.encode();
    assert_eq!(
        Cartridge::decode(&registry, &canonical)
            .expect("roundtrip")
            .encode(),
        canonical
    );
    let caps = resources::capabilities(&package).expect("capability");
    assert!(caps.audio_input && caps.audio_output);
    assert!(!caps.note_input && !caps.interpreted);
    assert_eq!(caps.controls, BOUNDS.len());
    let state = package.launch();
    assert_eq!(
        resources::native_buffer_bytes(&state),
        afterimage::buffer_bytes(TARGET.sample_rate)
    );
    assert!(resources::native_buffer_bytes(&state) > 69_000_000);
    let report = author::test(&registry, &package).expect("audition");
    assert_eq!(report.frames, 96_000);
}

#[test]
fn full_manual_controller_table_is_mapped() {
    use afterimage_midi::{cc, program, Message};
    for number in (5..=31).chain([34, 35, 45, 46, 47, 48, 93, 102]) {
        assert!(cc(number, 0).is_some(), "CC {number}");
    }
    assert_eq!(
        cc(102, 127),
        Some(Message::Parameter {
            id: afterimage::BYPASS as u32,
            value: 0.0
        })
    );
    assert_eq!(
        cc(18, 5),
        Some(Message::Parameter {
            id: afterimage::STEPPED_SPEED as u32,
            value: 4.0
        })
    );
    for number in 1..=44 {
        assert!(matches!(program(number), Some(Message::Scene { .. })));
    }
    for number in 45..=60 {
        assert_eq!(program(number), Some(Message::UserSlot(number - 45)));
    }
    assert_eq!(program(0), None);
    assert_eq!(program(61), None);
    assert_eq!(cc(0, 0), None);
}
