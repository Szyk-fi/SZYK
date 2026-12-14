use rove_runtime::{
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    stream::{self, Stream, FRAMES, PACKET_BYTES},
};
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};
static TEMP: AtomicU64 = AtomicU64::new(0);
struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rove-stream-{}-{}",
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

fn peak(packet: &[u8], channel: usize) -> f32 {
    assert_eq!(&packet[..4], b"ROV1");
    assert_eq!(packet.len(), PACKET_BYTES);
    packet[4..]
        .as_chunks::<12>()
        .0
        .iter()
        .map(|frame| {
            let start = channel * 4;
            f32::from_le_bytes(frame[start..start + 4].try_into().expect("float")).abs()
        })
        .fold(0.0, f32::max)
}

#[test]
fn persistent_stream_preserves_notes_live_controls_and_cv() {
    let dir = Dir::new();
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    for text in [
        include_str!("../../../cartridges/reference_poly.roveapp"),
        include_str!("../../../cartridges/adsr.roveapp"),
    ] {
        store
            .install(
                &registry,
                &Cartridge::decode(&registry, text).expect("package"),
            )
            .expect("install");
    }
    let mut stream = Stream::new(&registry, &store, "reference_poly", 1).expect("stream");
    let mut packet = [0; PACKET_BYTES];
    stream.command("block 60,64,67 gain=0.5").expect("note");
    stream.render(&mut packet).expect("render");
    assert!(peak(&packet, 0) > 0.01);
    stream.command("block 60,64,67 gain=0").expect("mute");
    stream.render(&mut packet).expect("ramp");
    stream.render(&mut packet).expect("silent");
    assert_eq!(peak(&packet, 0), 0.0);
    stream.command("block 60,64,67 gain=0.5").expect("unmute");
    stream.render(&mut packet).expect("held");
    assert!(peak(&packet, 0) > 0.01);
    stream.command("block -").expect("release");
    for _ in 0..4 {
        stream.render(&mut packet).expect("tail");
    }
    assert_eq!(peak(&packet, 0), 0.0);
    assert!(stream.command("block 128").is_err());
    assert!(stream.command("block 60 gain=NaN").is_err());
    assert!(stream.command("block 60 gain=0 gain=1").is_err());
    let mut cv = Stream::new(&registry, &store, "adsr", 1).expect("CV");
    cv.command("block 60 attack=0").expect("gate");
    cv.render(&mut packet).expect("render");
    assert_eq!(peak(&packet, 0), 0.0);
    assert!(peak(&packet, 2) > 0.99);
    assert!(stream::serve(cv, Cursor::new(vec![b'x'; 4097]), Vec::new()).is_err());
}

#[test]
fn subprocess_pull_protocol_has_fixed_packets_and_clean_shutdown() {
    let dir = Dir::new();
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/reference_poly.roveapp"),
    )
    .expect("package");
    store.install(&registry, &package).expect("install");
    let mut child = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .args([
            "preview",
            "stream",
            dir.0.to_str().expect("path"),
            "reference_poly",
            "1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("process");
    let mut input = child.stdin.take().expect("stdin");
    let mut output = child.stdout.take().expect("stdout");
    let mut packet = [0; PACKET_BYTES];
    for command in ["block 69 gain=0.5\n", "block 69\n"] {
        input.write_all(command.as_bytes()).expect("write");
        input.flush().expect("flush");
        output.read_exact(&mut packet).expect("packet");
        assert!(peak(&packet, 0) > 0.01);
    }
    assert_eq!(FRAMES, 1024);
    input.write_all(b"quit\n").expect("quit");
    drop(input);
    assert!(child.wait().expect("exit").success());
}

#[test]
fn velocity_snapshots_scale_notes_and_reject_invalid_values() {
    let dir = Dir::new();
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/reference_poly.roveapp"),
    )
    .expect("package");
    store.install(&registry, &package).expect("install");
    let render = |velocity| {
        let mut stream = Stream::new(&registry, &store, "reference_poly", 1).expect("stream");
        let mut packet = [0; PACKET_BYTES];
        stream
            .command(&format!("block 69:{velocity}"))
            .expect("note");
        stream.render(&mut packet).expect("attack");
        stream.render(&mut packet).expect("held");
        peak(&packet, 0)
    };
    let quiet = render(32);
    let loud = render(127);
    assert!(quiet > 0.0);
    assert!((quiet / loud - 32.0 / 127.0).abs() < 1e-5);
    let mut stream = Stream::new(&registry, &store, "reference_poly", 1).expect("stream");
    for invalid in [
        "block 69:0",
        "block 69:128",
        "block 69:1,69:2",
        "block 69:abc",
    ] {
        assert!(stream.command(invalid).is_err());
    }
}
