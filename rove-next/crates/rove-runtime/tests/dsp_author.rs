use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};
static TEMP: AtomicU64 = AtomicU64::new(0);
struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn executable_draft_audition_is_bounded_and_create_only() {
    let dir = Dir(std::env::temp_dir().join(format!(
        "rove-dsp-draft-{}-{}",
        std::process::id(),
        TEMP.fetch_add(1, Ordering::Relaxed)
    )));
    fs::create_dir(&dir.0).expect("directory");
    let source = dir.0.join("draft.rovedsp");
    let wav = dir.0.join("preview.wav");
    fs::write(
        &source,
        include_str!("../../../app-maker/examples/stereo_memory.rovedsp"),
    )
    .expect("draft");
    let run = |cmd: &str, output: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rove-runtime"));
        command.args(["dsp", cmd]).arg(&source);
        if output {
            command.arg(&wav);
        }
        command.output().expect("run")
    };
    assert!(run("check", false).status.success());
    assert!(!wav.exists());
    let output = run("audition", true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let data = fs::read(&wav).expect("wav");
    assert_eq!(&data[..4], b"RIFF");
    assert_eq!(data.len(), 44 + 48000 * 4);
    assert!(data[44..].iter().any(|&v| v != 0));
    assert!(!run("audition", true).status.success());
    assert_eq!(fs::read(&wav).expect("unchanged"), data);
    fs::write(&source, "ROVE-DSP 1\ncall host\nout 0 1\n").expect("invalid");
    assert!(!run("check", false).status.success());
    assert_eq!(fs::read_dir(&dir.0).expect("files").count(), 2);
}
