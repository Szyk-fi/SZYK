//! End-to-end development gate through the shipping CLI, not mock commands.
use rove_runtime::{stream::PACKET_BYTES, stream_analysis::ANALYSIS_BYTES};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("runtime");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input)
        .expect("write");
    let out = child.wait_with_output().expect("output");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

#[test]
fn author_export_install_navigate_recover_and_route_executable_cartridge() {
    let dir =
        Dir(std::env::temp_dir().join(format!("rove-development-workflow-{}", std::process::id())));
    fs::create_dir(&dir.0).expect("directory");
    let source = dir.0.join("draft.rovesrc");
    let exported = dir.0.join("effect.roveapp");
    let synth = dir.0.join("synth.roveapp");
    let store = dir.0.join("store");
    let recovery = dir.0.join("recovery");
    let arrangement = dir.0.join("rack.rovearr");
    fs::write(
        &source,
        include_str!("../../../app-maker/examples/stereo_memory.rovesrc"),
    )
    .expect("source");
    fs::write(
        &synth,
        include_str!("../../../cartridges/reference_poly.roveapp"),
    )
    .expect("synth");
    let s = source.to_str().expect("path");
    let e = exported.to_str().expect("path");
    let root = store.to_str().expect("path");
    let checkpoint = recovery.to_str().expect("path");
    let rack = arrangement.to_str().expect("path");
    run(&["author", "export", s, e], b"");
    assert!(!store.exists());
    run(&["cartridge", "install", root, e], b"");
    run(
        &["cartridge", "install", root, synth.to_str().expect("path")],
        b"",
    );
    let result = run(&["host", root, checkpoint],
        b"launch reference_poly 1\nview\nencoder 1 0 0.25\norientation portrait\nencoder 1 0 0.9\nview\nnote 0 69 127\nrender\nsave-session stable\nquit\n");
    let rows = String::from_utf8(result.stdout).expect("response");
    assert!(rows.contains("ok view 1 0 0 0 1920 1080 gain=0.5"));
    assert!(rows.contains("error Stale"));
    assert!(rows.contains("ok view 2 0 0 0 1080 1920 gain=0.25"));
    assert!(rows.contains("ok peak "));
    let recovered = run(
        &["host", root, checkpoint],
        b"load-session stable\nstate 0\nquit\n",
    );
    assert!(String::from_utf8_lossy(&recovered.stdout).contains("ok state gain=0.25"));
    run(
        &[
            "arrangement",
            "build",
            root,
            rack,
            "add:reference_poly:1",
            "add:stereo_memory:1",
            "audio:0:1:0",
            "out:1",
        ],
        b"",
    );
    let rendered = run(
        &["arrangement", "stream", root, rack],
        b"block2 69:127\nblock2 69:127\nquit\n",
    );
    let size = PACKET_BYTES + ANALYSIS_BYTES;
    assert_eq!(rendered.stdout.len(), size * 2);
    assert_eq!(&rendered.stdout[..4], b"ROV2");
    assert_eq!(&rendered.stdout[size..size + 4], b"ROV2");
    assert!(rendered.stdout[4..PACKET_BYTES]
        .as_chunks::<12>()
        .0
        .iter()
        .any(|frame| { f32::from_le_bytes(frame[..4].try_into().expect("float")).abs() > 0.01 }));
}
