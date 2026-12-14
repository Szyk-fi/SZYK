use rove_runtime::{
    builtins, cartridge::Cartridge, cartridge_store::Store, fm_app, fm_store,
};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn live_capture_resolves_focused_voice_without_overwrite_or_state_changes() {
    let dir = Fixture(std::env::temp_dir().join(format!(
        "rove-fm-capture-{}",
        std::process::id()
    )));
    fs::create_dir(&dir.0).expect("directory");
    let registry = builtins::registry().expect("registry");
    let root = dir.0.join("cartridges");
    let store = Store::open(&root).expect("store");
    for text in [
        include_str!("../../../cartridges/fm_six.roveapp"),
        include_str!("../../../cartridges/reference_poly.roveapp"),
    ] {
        let package = Cartridge::decode(&registry, text).expect("package");
        store.install(&registry, &package).expect("install");
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .arg("host")
        .arg(&root)
        .arg(dir.0.join("host-sessions"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("host");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(
            b"launch fm_six 1\nset 0 op6_rate1 0.51\nfm-algorithm 1 31\nstate 0\n\
              fm-capture 1 first\nstate 0\nlaunch fm_six 1\nfm-capture 1 stale\n\
              fm-capture 2 second\nfm-capture 2 first\nfm-capture 2 ../bad\n\
              fm-capture 2 too_long_id\nlaunch reference_poly 1\nfm-capture 3 other\nquit\n",
        )
        .expect("commands");
    let result = child.wait_with_output().expect("responses");
    assert!(result.status.success());
    let replies = String::from_utf8(result.stdout).expect("UTF8");
    let rows: Vec<_> = replies.lines().collect();
    assert_eq!(rows.len(), 14, "{replies}");
    assert!(rows[4].starts_with("ok fm-captured first "));
    assert_eq!(rows[3], rows[5]);
    assert!(rows[7].starts_with("error "));
    assert!(rows[8].starts_with("ok fm-captured second "));
    for index in [9, 10, 11, 13] {
        assert!(rows[index].starts_with("error "), "{}", rows[index]);
    }
    let library = fm_store::Store::open(&dir.0.join("fm-library")).expect("library");
    let entries = library.list().expect("entries");
    assert_eq!(entries.len(), 2);
    let mut expected = registry.defaults("fm_six").expect("state");
    expected.set("op6_rate1", 50.0).expect("rate");
    expected.set("algorithm", 31.0).expect("algorithm");
    let first = fm_app::resolved_patch(&expected).expect("patch");
    let second =
        fm_app::resolved_patch(&registry.defaults("fm_six").expect("state")).expect("patch");
    for (entry, patch) in entries.iter().zip([first, second]) {
        assert_eq!(entry.voices, 1);
        let voice = library
            .resolve(&entry.id, entry.checksum, 0)
            .expect("captured patch");
        assert_eq!(&voice.bytes()[..145], &patch.bytes()[..145]);
        assert_eq!(fm_store::name(&voice), entry.id);
    }
}
