use rove_audio::reference_render::StereoRender;
use rove_runtime::{
    media_store::{Error, MediaStore},
    sample_bank::Bank,
};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};
use std::fs;

#[test]
fn immutable_media_binding_prepares_real_audio_and_rejects_replaced_assets() {
    let root = std::env::temp_dir().join(format!("rove-media-{}", std::process::id()));
    fs::create_dir(&root).expect("directory");
    let source = root.join("source.wav");
    let make_wav = |value| {
        let render = StereoRender::from_channels(48000, vec![value; 256], vec![-value; 256])
            .expect("render");
        let mut bytes = Vec::new();
        render.write_wav(&mut bytes).expect("wav");
        bytes
    };
    let original = make_wav(0.25);
    fs::write(&source, &original).expect("source");
    let store = MediaStore::open(&root.join("media")).expect("store");
    assert!(matches!(
        store.import("../escape", &source),
        Err(Error::InvalidPath)
    ));
    let asset = store.import("tone", &source).expect("import");
    assert!(matches!(
        store.import("tone", &source),
        Err(Error::AlreadyInstalled)
    ));
    assert_eq!(store.list().expect("catalog"), vec![asset.clone()]);
    let manifest = format!(
        "ROVE-SAMPLE-BANK 1\nasset tone {:016x}\nzone tone 60 0 127 1 127 0 1 0 0 0 gate 0 0\nend\n",
        asset.checksum
    );
    let bank = Bank::decode(&manifest).expect("bank");
    let mut player = bank.prepare(&store, TARGET).expect("prepare");
    assert!(player.note(NoteEvent::On {
        channel: 0,
        key: 60,
        velocity: 127
    }));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    player.process(&mut l, &mut r);
    assert!(l.iter().all(|v| (*v - 0.25).abs() < 0.00004));
    assert!(r.iter().all(|v| (*v + 0.25).abs() < 0.00004));
    let invalid = manifest.replace("gate 0 0", "loop 0 999");
    assert!(Bank::decode(&invalid)
        .expect("syntax")
        .prepare(&store, TARGET)
        .is_err());
    let path = root.join("media/tone.wav");
    assert_eq!(fs::read(&path).expect("bytes"), original);
    fs::write(&path, make_wav(0.5)).expect("external replacement");
    assert!(bank.prepare(&store, TARGET).is_err());
    l.fill(0.0);
    r.fill(0.0);
    player.process(&mut l, &mut r);
    assert!(l.iter().all(|v| (*v - 0.25).abs() < 0.00004));
    assert!(Bank::decode(&manifest.replace("asset tone", "asset ../tone")).is_err());
    fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn analysis_cli_is_bound_to_the_imported_asset_identity() {
    use std::process::Command;

    let root = std::env::temp_dir().join(format!("rove-analysis-{}", std::process::id()));
    fs::create_dir(&root).expect("directory");
    let source = root.join("source.wav");
    let left: Vec<_> = (0..12000)
        .map(|i| (core::f64::consts::TAU * 440.0 * f64::from(i) / 48000.0).sin() as f32 * 0.5)
        .collect();
    let right = left.iter().map(|&v| -v).collect();
    let render = StereoRender::from_channels(48000, left, right).expect("render");
    let mut bytes = Vec::new();
    render.write_wav(&mut bytes).expect("wav");
    fs::write(&source, &bytes).expect("write");
    let media = root.join("media");
    let store = MediaStore::open(&media).expect("store");
    let asset = store.import("tone", &source).expect("import");
    let hash = format!("{:016x}", asset.checksum);
    let command = |hash: &str| {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(["media", "analyze"])
            .arg(&media)
            .args(["tone", hash])
            .output()
            .expect("command")
    };
    let reply = command(&hash);
    assert!(reply.status.success());
    let text = String::from_utf8(reply.stdout).expect("output");
    assert!(text.starts_with(&format!("analysis1\ttone\t{hash}\t48000\t12000\n")));
    assert_eq!(
        text.lines()
            .filter(|row| row.starts_with("chroma\t"))
            .count(),
        12
    );
    let pitch = text
        .lines()
        .find_map(|row| row.strip_prefix("pitch\t"))
        .expect("pitch");
    let hz: f64 = pitch
        .split('\t')
        .next()
        .expect("frequency")
        .parse()
        .expect("number");
    assert!((hz - 440.0).abs() < 2.0);
    assert!(!command("0000000000000000").status.success());
    let mut changed = bytes;
    *changed.last_mut().expect("sample byte") ^= 1;
    fs::write(media.join("tone.wav"), changed).expect("external replacement");
    assert!(!command(&hash).status.success());
    fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn similar_cli_orders_explicit_candidates_and_checks_identity() {
    use std::process::Command;

    let root = std::env::temp_dir().join(format!("rove-similar-{}", std::process::id()));
    fs::create_dir(&root).expect("directory");
    let media = root.join("media");
    let store = MediaStore::open(&media).expect("store");
    let install = |id: &str, hz: f64, gain: f64| {
        let left: Vec<_> = (0..12000)
            .map(|i| ((core::f64::consts::TAU * hz * f64::from(i) / 48000.0).sin() * gain) as f32)
            .collect();
        let render = StereoRender::from_channels(48000, left.clone(), left).expect("render");
        let mut bytes = Vec::new();
        render.write_wav(&mut bytes).expect("wav");
        let path = root.join(format!("{id}.wav"));
        fs::write(&path, bytes).expect("write");
        let asset = store.import(id, &path).expect("import");
        format!("{:016x}", asset.checksum)
    };
    let a = install("query", 440.0, 0.5);
    let b = install("near", 440.0, 0.25);
    let c = install("far", 1000.0, 0.5);
    let d = install("silent", 440.0, 0.0);
    let run = |pairs: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(["media", "similar"])
            .arg(&media)
            .args(["query", a.as_str()])
            .args(pairs)
            .output()
            .expect("command")
    };
    let reply = run(&["far", &c, "near", &b, "silent", &d]);
    assert!(reply.status.success());
    let text = String::from_utf8(reply.stdout).expect("output");
    let rows: Vec<_> = text.lines().collect();
    assert!(rows[0].starts_with("similar1\tquery\t"));
    assert!(rows[1].starts_with("match\tnear\t"));
    assert!(rows[2].starts_with("match\tfar\t"));
    assert!(rows[3].starts_with("skip\tsilent\t"));
    assert!(!run(&["near", "0000000000000000"]).status.success());
    assert!(!run(&["near", &b, "near", &b]).status.success());
    fs::remove_dir_all(root).expect("cleanup");
}
