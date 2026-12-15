//! Exercise the real compiled runtime through the isolated lab supervisor.
#[cfg(unix)]
#[test]
fn phase_one_worker_and_recovery_contract() {
    let simulator = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../simulator");
    for script in ["test_qualify.py", "qualify.py"] {
        let mut command = std::process::Command::new("python3");
        command.arg("-B").arg(simulator.join(script));
        if script == "qualify.py" {
            command
                .arg("--runtime")
                .arg(env!("CARGO_BIN_EXE_rove-runtime"))
                .arg("--host-only");
        }
        let output = command.output().expect("qualification worker");
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
