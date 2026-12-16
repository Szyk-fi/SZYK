use rove_runtime::{builtins, cartridge::Cartridge, cartridge_store::Store, resources};

#[test]
fn preview_reports_exact_release_resource_reservation_without_mutating_package() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_ladder_lab-1.roveapp"),
    )
    .expect("package");
    let root = std::env::temp_dir().join(format!(
        "rove-preview-resources-{}",
        std::process::id()
    ));
    std::fs::create_dir(&root).expect("temporary directory");
    let store = Store::open(&root).expect("store");
    store.install(&registry, &package).expect("install");
    let state = package.launch();
    let expected = resources::account([&state]).expect("reservation");
    let caps = resources::capabilities(&package).expect("capabilities");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .args(["preview", "resources"])
        .arg(&root)
        .args([package.id(), "1"])
        .output()
        .expect("preview command");
    let stored = store.get(&registry, package.id(), 1).expect("installed");
    std::fs::remove_dir_all(&root).expect("cleanup");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(stored.encode(), package.encode());
    assert_eq!(
        String::from_utf8(output.stdout).expect("text").trim(),
        format!(
            "resources\t1\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            expected.ram_bytes,
            resources::native_buffer_bytes(&state),
            expected.instructions_per_frame,
            u8::from(caps.audio_input),
            u8::from(caps.audio_output),
            u8::from(caps.note_input),
            caps.signal_inputs,
            caps.signal_outputs,
            caps.controls,
            caps.actions,
        )
    );
}
