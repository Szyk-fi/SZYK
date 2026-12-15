use std::process::Command;

#[test]
fn profile_matches_sdk_and_core() {
    let output = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .arg("device-profile")
        .output()
        .expect("profile");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).expect("utf8");
    assert!(text.starts_with("ROVE-DEVICE 1\n"));
    for row in [
        format!("audio_rate={}", rove_sdk::TARGET.sample_rate),
        format!("audio_frames={}", rove_sdk::TARGET.max_frames),
        format!("ram_bytes={}", rove_core::device::RAM_BYTES),
        format!("gpu_lab_bytes={}", rove_core::device::GPU_LAB_BYTES),
    ] {
        assert!(text.lines().any(|line| line == row));
    }
}

#[test]
fn profile_rejects_extra_arguments() {
    let output = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .args(["device-profile", "unexpected"])
        .output()
        .expect("profile");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}
