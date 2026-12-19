use rove_runtime::{builtins, cartridge::Cartridge, cartridge_store::Store};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pcm(row: &str) -> Vec<f32> {
    let fields: Vec<_> = row.split_ascii_whitespace().collect();
    assert_eq!(&fields[..4], ["ok", "pcm1", "48000", "128"]);
    assert_eq!(fields.len(), 5);
    assert_eq!(fields[4].len(), 2048);
    let bytes: Vec<_> = fields[4]
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).expect("ASCII"), 16).expect("hex"))
        .collect();
    bytes
        .chunks(4)
        .map(|sample| f32::from_le_bytes(sample.try_into().expect("sample")))
        .collect()
}

#[test]
fn operator_pcm_survives_focus_changes_and_session_restore() {
    let dir = Fixture(std::env::temp_dir().join(format!("rove-transport-{}", std::process::id())));
    fs::create_dir(&dir.0).expect("directory");
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    for text in [
        include_str!("../../../cartridges/reference_poly.roveapp"),
        include_str!("../../../cartridges/adsr_performance.roveapp"),
        include_str!("../../../cartridges/reactive_poly.roveapp"),
        include_str!("../../../cartridges/stereo_memory.roveapp"),
        include_str!("../../../cartridges/fm_six.roveapp"),
    ] {
        let package = Cartridge::decode(&registry, text).expect("package");
        store.install(&registry, &package).expect("install");
    }
    let run = |requests: &[u8]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .arg("host")
            .arg(&dir.0)
            .arg(dir.0.join("checkpoints"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("host");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(requests)
            .expect("request");
        let result = child.wait_with_output().expect("host response");
        assert!(result.status.success());
        String::from_utf8(result.stdout).expect("UTF8")
    };
    let result = run(b"launch reference_poly 1\nset 0 gain 0.25\nnote 0 69 127\nrender-pcm\nlaunch adsr_performance 1\nhome\nrender-pcm\nstrip 0 1 1 0\nrender-pcm\nstrip 0 1 0 0\nsave-session mix\nquit\n");
    let rows: Vec<_> = result.lines().collect();
    assert_eq!(rows.len(), 11);
    for index in [3, 6] {
        let samples = pcm(rows[index]);
        assert_eq!(samples.len(), 256);
        assert!(samples.iter().all(|v| v.is_finite() && v.abs() <= 0.95));
        assert!(samples.iter().any(|v| v.abs() > 0.001));
        assert!(samples.chunks(2).all(|pair| pair[0] == pair[1]));
    }
    assert!(pcm(rows[8]).iter().all(|&v| v == 0.0));
    let timing = run(b"audio-timing\nrender-pcm\nrender-pcm\naudio-timing\nquit\n");
    let rows: Vec<_> = timing.lines().collect();
    assert_eq!(rows[0], "ok audio-timing 0 0 0 0 0 0 2666666");
    assert!(rows[3].starts_with("ok audio-timing 2 "));
    let probe = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .arg("audio-probe")
        .arg(&dir.0)
        .arg(dir.0.join("checkpoints/mix.rovehost"))
        .args(["16", "0"])
        .output()
        .expect("probe");
    assert!(probe.status.success());
    let report = String::from_utf8(probe.stdout).expect("report");
    assert!(report.starts_with("audio-timing 16 "));
    assert!(report.contains("pushed 2048 delivered 2048 silent 0 underruns 0 overruns 0"));
    let navigation = run(b"launch adsr_performance 1\nview-info\npage 1 1\nview-info\nmaster 0.5\nmaster-level\nquit\n");
    let rows: Vec<_> = navigation.lines().collect();
    assert!(rows[1].starts_with("ok view-info 1 0 2 1 "));
    assert!(rows[1].contains("pluck"));
    assert!(rows[3].starts_with("ok view-info 2 0 2 1 "));
    assert_eq!(rows[5], "ok master 0.5");
    let fm = run(b"launch fm_six 1\nview\nview-detail\npage 1 1\nview-detail\nencoder 2 0 0.01\nview-detail\nquit\n");
    let rows: Vec<_> = fm.lines().collect();
    assert!(rows[1].starts_with("ok view 1 0 0 0 1920 1080 "));
    assert!(rows[1].ends_with("factory=0"));
    assert!(rows[2].ends_with("factory=0:0:7"));
    assert!(rows[4].contains("op6_rate1=0:-1:99"));
    assert!(rows[4].contains("@eg=6:255:"));
    assert!(rows[6].contains("@eg=6:254:0:"));
    assert!(rows[6].contains("op6_rate1=0.01:-1:99"));
    let padded = run(b"launch fm_six 1\nview-detail\n  view-detail \t\nview\n view \t\nquit\n");
    let rows: Vec<_> = padded.lines().collect();
    assert_eq!(rows[1], rows[2]);
    assert!(rows[1].contains("@fm="));
    assert_eq!(rows[3], rows[4]);
    assert!(!rows[3].contains("@fm="));
    let routing = run(b"launch fm_six 1\nview-detail\nfm-algorithm 1 31\nview-detail\nfm-algorithm 0 0\nfm-algorithm 1 32\nview-detail\nfm-algorithm 1 -1\nview-detail\nquit\n");
    let rows: Vec<_> = routing.lines().collect();
    assert!(rows[1].contains("@fm="));
    assert!(rows[3].contains("@fm=31:"));
    assert!(rows[3].contains(":0:63:1:0:0:0:0:0:0"));
    assert!(rows[4].starts_with("error "));
    assert!(rows[5].starts_with("error "));
    assert_eq!(rows[3], rows[6]);
    assert_eq!(rows[1], rows[8]);
    let system = run(b"system\nlaunch reference_poly 1\nsystem\nhome\norientation portrait\nsystem\nsuspend 0\nsystem\nquit\n");
    let rows: Vec<_> = system.lines().collect();
    assert_eq!(rows[0], "ok system 0 1920 1080 - 0 0 128 0 256");
    assert_eq!(rows[2], "ok system 1 1920 1080 0 1 1 128 0 256");
    assert_eq!(rows[5], "ok system 3 1080 1920 - 1 1 128 0 256");
    assert_eq!(rows[7], "ok system 3 1080 1920 - 0 1 128 0 256");
    let visual = run(b"visual\nlaunch reactive_poly 1\nvisual\nset 0 gain 0.25\nvisual\nnote 0 69 127\nrender-pcm\ntelemetry\nhome\nvisual\nquit\n");
    let rows: Vec<_> = visual.lines().collect();
    assert!(rows[0].starts_with("error "));
    assert!(rows[2].starts_with("ok visual 1 0 amber|gain=0.5|"));
    assert!(rows[2].contains("meter 100 180 800 90 ffb847 peak"));
    assert!(rows[4].starts_with("ok visual 1 0 amber|gain=0.25|"));
    let fields: Vec<_> = rows[7].split_ascii_whitespace().collect();
    assert_eq!(&fields[..3], ["ok", "telemetry", "128"]);
    assert!(fields[3].parse::<f32>().expect("peak") > 0.0);
    assert!(fields[4].parse::<f32>().expect("rms") > 0.0);
    assert_eq!(fields[5].len(), 513 * 8);
    assert!(fields[5].bytes().any(|b| b != b'0'));
    assert!(rows[9].starts_with("error "));
    let patch = run(b"launch reference_poly 1\nlaunch stereo_memory 1\naudio-connect 0 1\naudio-patches\nstrip 0 0 0 0\nnote 0 69 127\nrender-pcm\naudio-disconnect 0 1\naudio-patches\nquit\n");
    let rows: Vec<_> = patch.lines().collect();
    assert_eq!(rows[2], "ok ok");
    assert_eq!(rows[3], "ok audio-patches 0:0 1:1 | 0:1");
    assert!(pcm(rows[6]).iter().any(|v| v.abs() > 0.001));
    assert_eq!(rows[8], "ok audio-patches 0:0 1:1 |");
    let restored = run(b"load-session mix\nstate 0\nrender-pcm\nnote 0 69 127\nrender-pcm\nquit\n");
    let rows: Vec<_> = restored.lines().collect();
    assert_eq!(rows[0], "ok ok");
    assert_eq!(rows[1], "ok state gain=0.25");
    // Checkpoint restores settings, not live note or effect-tail state.
    assert!(pcm(rows[2]).iter().all(|&v| v == 0.0));
    assert!(pcm(rows[4]).iter().any(|v| v.abs() > 0.001));
}

#[test]
fn acknowledged_rolling_recovery_survives_abrupt_host_exit() {
    let dir = Fixture(std::env::temp_dir().join(format!("rove-recovery-{}", std::process::id())));
    fs::create_dir(&dir.0).expect("directory");
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/reference_poly.roveapp"),
    )
    .expect("package");
    store.install(&registry, &package).expect("install");
    let checkpoints = dir.0.join("checkpoints");
    let spawn = || {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .arg("host")
            .arg(&dir.0)
            .arg(&checkpoints)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("host")
    };
    let mut child = spawn();
    let mut input = child.stdin.take().expect("stdin");
    let mut output = BufReader::new(child.stdout.take().expect("stdout"));
    for command in [
        "launch reference_poly 1",
        "set 0 gain 0.25",
        "save-session named",
        "save-recovery",
        "set 0 gain 0.5",
        "master 0.75",
        "save-recovery",
        "set 0 gain 0.9",
    ] {
        writeln!(input, "{command}").expect("write");
        let mut reply = String::new();
        output.read_line(&mut reply).expect("reply");
        assert!(reply.starts_with("ok "), "{command}: {reply}");
    }
    child.kill().expect("abrupt exit");
    assert!(!child.wait().expect("exit").success());
    drop(input);
    drop(output);
    let restore = |requests: &[u8]| {
        let mut child = spawn();
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(requests)
            .expect("write");
        let result = child.wait_with_output().expect("result");
        assert!(result.status.success());
        String::from_utf8(result.stdout).expect("UTF8")
    };
    let result = restore(b"load-recovery\nstate 0\nmaster-level\nload-recovery\nquit\n");
    assert!(result.starts_with("ok ok\nok state gain=0.5\nok master 0.75\nerror "));
    let named = restore(b"load-session named\nstate 0\nquit\n");
    assert_eq!(named, "ok ok\nok state gain=0.25\n");
    fs::write(checkpoints.join(".rove-recovery"), "corrupt").expect("corrupt");
    let rejected = restore(b"load-recovery\nlist\nquit\n");
    assert!(rejected.starts_with("error "));
    assert!(rejected.ends_with("ok focus -\n"));
}
