use rove_audio::fm_instrument::{factory, sysex};
use rove_runtime::{builtins, cartridge::Cartridge, cartridge_store::Store, fm_store};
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
fn suspended_load_is_scoped_exact_and_non_destructive() {
    let dir = Fixture(std::env::temp_dir().join(format!("rove-fm-load-{}", std::process::id())));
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
    let library = fm_store::Store::open(&dir.0.join("fm-library")).expect("library");
    let patch = factory::patch(4).expect("patch");
    let packet = sysex::encode_single(&patch, 0).expect("packet");
    let bank = library.install("original", &packet).expect("install");
    let hash = format!("{:016x}", bank.checksum);
    let wrong = format!("{:016x}", bank.checksum ^ 1);
    let mut child = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .arg("host")
        .arg(&root)
        .arg(dir.0.join("host-sessions"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("host");
    let commands = format!(
        "launch fm_six 1\nset 0 gain 0.25\nstate 0\n\
         fm-load 1 library original {hash} 0\nstate 0\nsuspend 0\n\
         fm-load 0 library original {hash} 0\n\
         fm-load 1 library original {wrong} 0\nstate 0\n\
         fm-load 1 library original {hash} 0\nstate 0\nfm-capture 1 loaded\n\
         fm-load 1 factory 99\nstate 0\n  fm-load\t1 factory 2\nstate 0\n\
         fm-capture 1 clean\nresume 0\nnote 0 69 100\nrender\n\
         launch reference_poly 1\nsuspend 1\nfm-load 2 factory 0\nquit\n"
    );
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(commands.as_bytes())
        .expect("commands");
    let result = child.wait_with_output().expect("responses");
    assert!(result.status.success());
    let replies = String::from_utf8(result.stdout).expect("UTF8");
    let rows: Vec<_> = replies.lines().collect();
    assert_eq!(rows.len(), 23, "{replies}");
    for index in [3, 6, 7, 12, 22] {
        assert!(rows[index].starts_with("error "), "{}", rows[index]);
    }
    assert_eq!(rows[2], rows[4]);
    assert_eq!(rows[2], rows[8]);
    assert_eq!(rows[9], "ok fm-loaded 0");
    assert!(rows[10].contains("gain=0.25"));
    assert_eq!(rows[10], rows[13]);
    assert_eq!(rows[14], "ok fm-loaded 0");
    assert!(rows[15].contains("gain=0.25"));
    assert!(rows[15].contains("op6_rate1=0"));
    assert!(rows[19].starts_with("ok peak "));
    for (name, expected) in [
        ("loaded", patch),
        ("clean", factory::patch(2).expect("factory")),
    ] {
        let entry = library
            .list()
            .expect("list")
            .into_iter()
            .find(|entry| entry.id == name)
            .expect("entry");
        let captured = library.resolve(name, entry.checksum, 0).expect("voice");
        assert_eq!(&captured.bytes()[..145], &expected.bytes()[..145]);
    }
    assert_eq!(
        library
            .resolve("original", bank.checksum, 0)
            .expect("original"),
        patch
    );
}
