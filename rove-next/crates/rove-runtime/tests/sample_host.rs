use rove_audio::reference_render::StereoRender;
use rove_runtime::{
    app_host::{snapshot, Host},
    author, builtins, cartridge_preset,
    cartridge_store::Store,
    media_store::MediaStore,
};
use rove_sdk::{midi::NoteEvent, TARGET};
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn sample_cartridge_export_deploy_performance_and_recovery() {
    let dir =
        Fixture(std::env::temp_dir().join(format!("rove-sample-host-{}", std::process::id())));
    fs::create_dir(&dir.0).expect("directory");
    let source = dir.0.join("source.wav");
    let mut wav = Vec::new();
    StereoRender::from_channels(48000, vec![0.25; 4096], vec![-0.25; 4096])
        .expect("audio")
        .write_wav(&mut wav)
        .expect("wav");
    fs::write(&source, &wav).expect("file");
    let media_path = dir.0.join("media");
    let media = MediaStore::open(&media_path).expect("media");
    let asset = media.import("tone", &source).expect("asset");
    let mut registry = builtins::registry().expect("registry");
    registry.enable_media(media).expect("enable");
    let store_path = dir.0.join("cartridges");
    let store = Store::open(&store_path).expect("store");
    let source = format!(
        "ROVE-AUTHOR 1\nid sampled_tone\nrelease 1\ntitle Sampled Tone\nicon synth\nengine sample_bank\ndefault gain=0.8\nbank\nROVE-SAMPLE-BANK 1\nasset tone {:016x}\nzone tone 60 0 127 1 127 0 1 0 0 0 loop 0 4096\nend\n",
        asset.checksum
    );
    let package = author::compile(&registry, &source).expect("compile");
    assert!(package.encode().starts_with("ROVE-CARTRIDGE 4\n"));
    let file = dir.0.join("sampled_tone.roveapp");
    let report = author::export(&registry, &source, &file).expect("export");
    assert!(report.peak > 0.01);
    let deployed = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .env("ROVE_MEDIA_STORE", &media_path)
        .args(["author", "deploy"])
        .arg(&store_path)
        .arg(&file)
        .output()
        .expect("deploy");
    assert!(deployed.status.success());
    let mut host = Host::new().expect("host");
    let id = host
        .launch(&registry, &store, "sampled_tone", 1)
        .expect("launch");
    host.performance_target(id, true).expect("route");
    let mut notes = [0; 128];
    notes[60] = 127;
    host.performance_notes(notes).expect("play");
    let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
    host.render(&mut l, &mut r).expect("render");
    assert!(l.iter().all(|v| (*v - 0.2).abs() < 0.00004));
    assert!(r.iter().all(|v| (*v + 0.2).abs() < 0.00004));
    host.set(&registry, id, "gain", 0.5).expect("gain");
    let saved = snapshot::encode(&host).expect("checkpoint");
    let mut restored = snapshot::decode(&registry, &store, &saved).expect("restore");
    assert_eq!(restored.state(id).expect("state").get("gain"), Some(0.5));
    restored
        .note(
            id,
            NoteEvent::On {
                channel: 0,
                key: 60,
                velocity: 127,
            },
        )
        .expect("note");
    restored.render(&mut l, &mut r).expect("render");
    assert!(l.iter().all(|v| (*v - 0.125).abs() < 0.00004));
    let state = host.state(id).expect("state");
    let preset = cartridge_preset::encode(&package, state).expect("preset");
    let altered = preset.replace("loop 0 4096", "loop 0 2048");
    assert!(cartridge_preset::decode(&registry, &package, &altered).is_err());
    fs::remove_file(media_path.join("tone.wav")).expect("remove external asset");
    assert!(snapshot::decode(&registry, &store, &saved).is_err());
    // Existing prepared instances are unaffected by media removal.
    host.render(&mut l, &mut r).expect("existing player");
    assert!(l.iter().any(|v| v.abs() > 0.01));
    restored.suspend(id).expect("suspend");
    assert!(restored.resume(&registry, id).is_err());
    assert!(!restored.instances().next().expect("instance").2);
}
