//! The patch tools an author or the App Maker drives from the shell.
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_rove-runtime");

fn run(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(BIN).args(args).output().expect("run");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn patch(name: &str) -> String {
    format!("{}/../../patches/{name}", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn blocks_lists_every_kind_with_its_ports() {
    let (ok, json, _) = run(&["patch", "blocks"]);
    assert!(ok);
    for kind in [
        "plaits.va",
        "osc",
        "ladder",
        "adsr",
        "lfo",
        "noise",
        "z1",
        "mul",
        "add",
    ] {
        assert!(json.contains(&format!("\"kind\": \"{kind}\"")), "{kind}");
    }
}

#[test]
fn check_passes_the_examples_and_fails_a_silent_patch() {
    for name in [
        "rove_analog.patch",
        "classic_sub.patch",
        "feedback_va.patch",
    ] {
        let (ok, out, err) = run(&["patch", "check", &patch(name)]);
        assert!(ok, "{name}: {out}{err}");
    }
    let dir = std::env::temp_dir().join(format!("rove-patch-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let silent = dir.join("silent.patch");
    std::fs::write(
        &silent,
        "ROVE-PATCH 1\nvoices 1\nblock env adsr\nwire voice.gate env.gate\nout 0 0\nend env\n",
    )
    .expect("write");
    let (ok, _, err) = run(&["patch", "check", silent.to_str().expect("path")]);
    assert!(!ok);
    assert!(err.contains("silent"), "{err}");
}

#[test]
fn cartridge_output_matches_the_bundled_cartridge() {
    let (ok, text, err) = run(&[
        "patch",
        "cartridge",
        &patch("classic_sub.patch"),
        "classic_sub",
        "Classic Sub",
        "ice",
        "0=0.45",
        "1=0.35",
        "2=0.6",
        "3=0.15",
    ]);
    assert!(ok, "{err}");
    assert_eq!(
        text,
        include_str!("../../../cartridges/classic_sub-1.roveapp")
    );
}
