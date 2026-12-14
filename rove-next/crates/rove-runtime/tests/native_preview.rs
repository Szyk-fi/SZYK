#[cfg(target_os = "macos")]
#[test]
fn native_preview_typechecks_against_macos_sdk() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../simulator/macos/Preview.swift");
    let output = std::process::Command::new("xcrun")
        .args(["swiftc", "-typecheck", "-parse-as-library"])
        .arg(&source)
        .arg(source.with_file_name("LiveAudio.swift"))
        .output()
        .expect("macOS SDK");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
