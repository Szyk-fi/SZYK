use rove_runtime::{
    author, builtins,
    cartridge_store::{read_package, Store},
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};
const SOURCE: &str = include_str!("../../../app-maker/examples/pulse_envelope.rovesrc");
static TEMP: AtomicU64 = AtomicU64::new(0);

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rove-author-test-{}-{}",
            std::process::id(),
            TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).expect("directory");
        Self(path)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn compiler_uses_engine_defaults_and_validates_every_action() {
    let registry = builtins::registry().expect("registry");
    let package = author::compile(&registry, SOURCE).expect("compile");
    assert_eq!(package.id(), "pulse_envelope");
    assert_eq!(package.engine(), "adsr");
    assert_eq!(package.launch().get("attack"), Some(0.1));
    assert_eq!(package.launch().get("release"), Some(0.4));
    assert_eq!(package.launch().get("sustain"), Some(0.7));
    assert_eq!(package.ui().expect("ui").pages().len(), 2);
    let result = author::test(&registry, &package).expect("smoke");
    assert_eq!(result.frames, 96000);
    assert!(result.signal_only);
    assert_eq!(result.peak, 0.0);
    assert_eq!(result.action_count, 2);
    let source = "ROVE-AUTHOR 1\nid quiet_poly\nrelease 1\ntitle Quiet Poly\nicon synth\nengine reference_poly\ndefault gain=0\n";
    let package = author::compile(&registry, source).expect("v1");
    assert!(package.ui().is_none());
    let result = author::test(&registry, &package).expect("silent valid synth");
    assert!(!result.signal_only);
    assert_eq!(result.peak, 0.0);
    assert_eq!(result.action_count, 0);
}

#[test]
fn invalid_author_sources_never_publish() {
    let registry = builtins::registry().expect("registry");
    let dir = Dir::new();
    let path = dir.0.join("candidate.roveapp");
    for invalid in [
        SOURCE.replace("engine adsr", "engine unknown"),
        SOURCE.replace("id pulse_envelope", "id ../system"),
        SOURCE.replace("default attack=0.1", "default attack=NaN"),
        SOURCE.replace("default attack=0.1", "default attack=1.1"),
        SOURCE.replace("default release=0.4", "default attack=0.4"),
        SOURCE.replace("default release=0.4\nui", "default release=0.4ui"),
        SOURCE.replace("control release", "control unknown"),
        SOURCE.replace("add release 0.15", "exec /bin/sh 0"),
        SOURCE.replace("end-ui", "end-ui\ntrailing"),
        "x".repeat(65537),
    ] {
        assert!(author::export(&registry, &invalid, &path).is_err());
        assert!(!path.exists());
    }
    assert_eq!(fs::read_dir(&dir.0).expect("files").count(), 0);
}

#[test]
fn cli_export_is_create_only_and_import_requires_explicit_install() {
    let registry = builtins::registry().expect("registry");
    let dir = Dir::new();
    let source = dir.0.join("draft.rovesrc");
    let output = dir.0.join("export.roveapp");
    let store_dir = dir.0.join("installed");
    fs::write(&source, SOURCE).expect("source");
    let store = Store::open(&store_dir).expect("store");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(args)
            .output()
            .expect("run")
    };
    let s = source.to_str().expect("path");
    let p = output.to_str().expect("path");
    let catalog = run(&["author", "catalog"]);
    assert!(catalog.status.success());
    assert!(String::from_utf8_lossy(&catalog.stdout)
        .contains("parameter\tadsr\tattack\tAttack\tLive\t"));
    let checked = run(&["author", "check", s]);
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(!output.exists());
    let exported = run(&["author", "export", s, p]);
    assert!(
        exported.status.success(),
        "{}",
        String::from_utf8_lossy(&exported.stderr)
    );
    assert_eq!(exported.stdout, b"tested\t96000\tcv\t0\t0\t2\n");
    let original = fs::read(&output).expect("file");
    assert!(!run(&["author", "export", s, p]).status.success());
    assert_eq!(fs::read(&output).expect("file"), original);
    assert!(run(&["author", "test", p]).status.success());
    assert!(store.list(&registry).expect("list").is_empty());
    let package = read_package(&registry, &output).expect("package");
    store
        .install(&registry, &package)
        .expect("explicit install");
    assert_eq!(store.list(&registry).expect("list").len(), 1);
    assert_eq!(
        store
            .get(&registry, "pulse_envelope", 1)
            .expect("installed")
            .encode(),
        package.encode()
    );
}

#[test]
fn draft_audition_renders_without_installation_and_refuses_overwrite() {
    let dir = Dir::new();
    let source = dir.0.join("draft.rovesrc");
    let wav = dir.0.join("preview.wav");
    fs::write(&source, SOURCE).expect("draft");
    let args = [
        "author",
        "audition",
        source.to_str().expect("path"),
        "69",
        wav.to_str().expect("path"),
    ];
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(args)
            .output()
            .expect("run")
    };
    let result = run();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let rows = String::from_utf8(result.stdout).expect("text");
    assert!(rows.starts_with("domain\tcv\npoint\t"));
    assert_eq!(rows.lines().count(), 251);
    assert!(rows.lines().skip(1).any(|line| line
        .split('\t')
        .next_back()
        .and_then(|v| v.parse::<f32>().ok())
        .is_some_and(|v| v > 0.5)));
    let bytes = fs::read(&wav).expect("wav");
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(bytes.len(), 44 + 96000 * 4);
    assert!(bytes[44..].iter().all(|&b| b == 0));
    assert!(!run().status.success());
    assert_eq!(fs::read(wav).expect("unchanged"), bytes);
    assert_eq!(fs::read_dir(&dir.0).expect("files").count(), 2);
}

#[test]
fn inspect_validates_source_and_preserves_visual_declarations() {
    let dir = Dir::new();
    let source = dir.0.join("styled.rovesrc");
    let styled = SOURCE.replace("ROVE-UI 1", "ROVE-UI 2\ntheme amber\nwidget attack knob");
    fs::write(&source, &styled).expect("source");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(["author", "inspect", source.to_str().expect("path")])
            .output()
            .expect("inspect")
    };
    let output = run();
    assert!(output.status.success());
    assert_eq!(output.stdout, styled.as_bytes());
    let registry = builtins::registry().expect("registry");
    let package = author::compile(&registry, &styled).expect("compile");
    assert_eq!(
        package.ui().expect("ui").theme(),
        Some(rove_runtime::cartridge_ui::Theme::Amber)
    );
    fs::write(&source, styled.replace("theme amber", "theme unknown")).expect("invalid");
    assert!(!run().status.success());
    assert_eq!(fs::read_dir(&dir.0).expect("files").count(), 1);
}

#[test]
fn tested_deploy_publishes_exact_release_without_restarting_live_host() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;

    let dir = Dir::new();
    let registry = builtins::registry().expect("registry");
    let store_dir = dir.0.join("store");
    let store = Store::open(&store_dir).expect("store");
    let old = author::compile(&registry, SOURCE).expect("old");
    store.install(&registry, &old).expect("install old");
    let next = SOURCE.replace("release 1", "release 2");
    let export = dir.0.join("next.roveapp");
    author::export(&registry, &next, &export).expect("export");
    let mut child = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .arg("host")
        .arg(&store_dir)
        .arg(dir.0.join("checkpoints"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("host");
    let mut input = child.stdin.take().expect("stdin");
    let mut output = BufReader::new(child.stdout.take().expect("stdout"));
    let mut request = |command: &str| {
        writeln!(input, "{command}").expect("write");
        let mut line = String::new();
        output.read_line(&mut line).expect("reply");
        line
    };
    assert_eq!(request("launch pulse_envelope 1"), "ok instance 0\n");
    assert_eq!(request("set 0 attack 0.25"), "ok ok\n");
    assert_eq!(store.list(&registry).expect("before").len(), 1);
    let deploy = || {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(["author", "deploy"])
            .arg(&store_dir)
            .arg(&export)
            .output()
            .expect("deploy")
    };
    let result = deploy();
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("installed\tpulse_envelope\t2"));
    assert!(!deploy().status.success());
    let bad = dir.0.join("bad.roveapp");
    fs::write(&bad, "not a cartridge").expect("invalid package");
    assert!(!Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .args(["author", "deploy"])
        .arg(&store_dir)
        .arg(&bad)
        .output()
        .expect("reject invalid")
        .status
        .success());
    let catalog = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .args(["preview", "catalog-all"])
        .arg(&store_dir)
        .output()
        .expect("catalog");
    assert!(catalog.status.success());
    assert_eq!(String::from_utf8_lossy(&catalog.stdout).lines().count(), 2);
    assert_eq!(request("launch pulse_envelope 2"), "ok instance 1\n");
    assert!(request("state 0").contains("attack=0.25"));
    assert!(request("state 1").contains("attack=0.1"));
    assert_eq!(store.list(&registry).expect("after").len(), 2);
    assert_eq!(
        store
            .get(&registry, "pulse_envelope", 1)
            .expect("old")
            .encode(),
        old.encode()
    );
    writeln!(input, "quit").expect("quit");
    assert!(child.wait().expect("exit").success());
}
