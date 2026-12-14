use rove_audio::foundry::texture::Settings;
use rove_runtime::{
    app_host::{rhythm, snapshot, Host},
    author, builtins,
    cartridge_store::Store,
    registry::Registry,
};
use rove_sdk::{midi::NoteEvent, TARGET};
use rove_transport::rhythm::{Gen, M_TEXTURE};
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

fn fixture(label: &str) -> (Fixture, Registry, Store) {
    let dir = Fixture(
        std::env::temp_dir().join(format!("rove-live-rhythm-{label}-{}", std::process::id())),
    );
    fs::create_dir(&dir.0).expect("directory");
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    for source in [
        include_str!("../../../migration/foundry_spatial_kit.rovesource"),
        include_str!("../../../migration/foundry_sources.rovesource"),
    ] {
        let package = author::compile(&registry, source).expect("compile");
        store.install(&registry, &package).expect("install");
    }
    (dir, registry, store)
}

fn single_lane() -> rove_transport::rhythm_scene::Scene {
    let mut scene = rhythm::starter_scene();
    scene.pattern.context.conductor.chaos = 0.0;
    for (i, lane) in scene.pattern.lanes.iter_mut().enumerate() {
        let hits = u8::from(i == 0);
        lane.a = Gen {
            human: 0.0,
            ..Gen::new(1, hits, 0)
        };
        lane.b = lane.a;
    }
    scene
}

fn render(host: &mut Host, frames: usize) -> Vec<[f32; 2]> {
    let mut audio = Vec::new();
    let mut remaining = frames;
    while remaining > 0 {
        let n = remaining.min(TARGET.max_frames);
        let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
        host.render(&mut l[..n], &mut r[..n]).expect("render");
        audio.extend(l[..n].iter().zip(&r[..n]).map(|(&l, &r)| [l, r]));
        remaining -= n;
    }
    audio
}

#[test]
fn live_clock_drives_real_audio_and_restores_stopped() {
    let (_dir, registry, store) = fixture("clock");
    let mut host = Host::new().expect("host");
    let id = host
        .launch(&registry, &store, "foundry_spatial_kit", 1)
        .expect("launch");
    let old = host
        .launch(&registry, &store, "foundry_sources_preview", 1)
        .expect("old");
    assert_eq!(host.rhythm_targets().collect::<Vec<_>>(), vec![id]);
    assert!(host.rhythm_bind(old, single_lane()).is_err());
    host.rhythm_bind(id, single_lane()).expect("bind");
    assert!(render(&mut host, 128).iter().all(|v| *v == [0.0; 2]));
    host.rhythm_start().expect("start");
    let original = render(&mut host, 1024);
    assert!(original.iter().any(|v| v[0].abs() > 0.001));
    let state = host.rhythm_status().expect("status");
    assert_eq!(state.frame, 1024);
    assert!(state.running && !state.overflow);
    host.home();
    assert!(host.rhythm_status().expect("still running").running);
    let mut context = state.scene.pattern.context;
    context.morph = 0.7;
    host.rhythm_context(context).expect("morph");
    host.rhythm_bpm(140.0).expect("tempo");
    assert!(host.rhythm_bind(id, single_lane()).is_err());
    assert!(host.rhythm_pattern(state.scene.pattern).is_err());
    let saved = snapshot::encode(&host).expect("snapshot");
    assert!(saved.starts_with("ROVE-HOST 5\n"));
    let mut restored = snapshot::decode(&registry, &store, &saved).expect("restore");
    let state = restored.rhythm_status().expect("restored binding");
    assert_eq!(state.id, id);
    assert_eq!(state.scene.bpm, 140.0);
    assert_eq!(state.scene.pattern.context.morph, 0.7);
    assert!(!state.running);
    assert_eq!(state.frame, 0);
    assert!(render(&mut restored, 128).iter().all(|v| *v == [0.0; 2]));
    restored.rhythm_start().expect("restart");
    assert!(render(&mut restored, 128)
        .iter()
        .any(|v| v[0].abs() > 0.001));
    let mut l = [0.42; 128];
    let mut r = [0.42; 127];
    let frame = restored.rhythm_status().expect("state").frame;
    assert!(restored.render(&mut l, &mut r).is_err());
    assert_eq!(l, [0.0; 128]);
    assert_eq!(r, [0.0; 127]);
    assert_eq!(restored.rhythm_status().expect("state").frame, frame);
    restored.suspend(id).expect("suspend");
    assert!(restored.rhythm_status().is_none());
    restored.resume(&registry, id).expect("resume");
    assert!(restored.rhythm_status().is_none());
    restored.rhythm_bind(id, single_lane()).expect("bind");
    restored.close(id).expect("close");
    assert!(restored.rhythm_status().is_none());
}

#[test]
fn textures_share_clock_and_persist_without_restarting_automatically() {
    let (_dir, registry, store) = fixture("texture");
    let mut host = Host::new().expect("host");
    let id = host
        .launch(&registry, &store, "foundry_spatial_kit", 1)
        .expect("launch");
    let mut scene = single_lane();
    scene.pattern.lanes[0].mode = M_TEXTURE;
    host.rhythm_bind(id, scene).expect("bind");
    host.rhythm_texture(
        0,
        Settings {
            rate: 1.0,
            scatter: 1.0,
            swell: 0.0,
        },
    )
    .expect("texture");
    let saved = snapshot::encode(&host).expect("snapshot");
    let mut restored = snapshot::decode(&registry, &store, &saved).expect("restore");
    host.rhythm_start().expect("start");
    restored.rhythm_start().expect("start");
    let a = render(&mut host, 48000);
    let b = render(&mut restored, 48000);
    assert_eq!(a, b);
    assert!(a.iter().any(|v| (v[0] - v[1]).abs() > 0.001));
    assert!(!host.rhythm_status().expect("status").overflow);
    host.rhythm_stop();
    let frame = host.rhythm_status().expect("status").frame;
    render(&mut host, 1024);
    assert_eq!(host.rhythm_status().expect("status").frame, frame);
    host.note(
        id,
        NoteEvent::On {
            channel: 0,
            key: 36,
            velocity: 127,
        },
    )
    .expect("MIDI remains available");
    assert!(render(&mut host, 128).iter().any(|v| v[0].abs() > 0.001));
}

#[test]
fn host_protocol_controls_live_clock_and_pcm() {
    let (dir, _registry, _store) = fixture("protocol");
    let mut child = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .arg("host")
        .arg(&dir.0)
        .arg(dir.0.join("checkpoints"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("host");
    let scene = rhythm::scene_hex(single_lane()).expect("scene");
    let request = format!(
        "launch foundry_spatial_kit 1\nrhythm-load 0 {scene}\nrhythm-status\nrhythm-start\nrender-pcm\nrhythm-status\nrhythm-stop\nsave-session beat\nquit\n"
    );
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(request.as_bytes())
        .expect("commands");
    let output = child.wait_with_output().expect("output");
    assert!(output.status.success());
    let reply = String::from_utf8(output.stdout).expect("utf8");
    let rows: Vec<_> = reply.lines().collect();
    assert_eq!(rows.len(), 8);
    assert!(rows[2].starts_with("ok rhythm-status 0 0 0 "));
    assert!(rows[4].starts_with("ok pcm1 48000 128 "));
    assert!(rows[5].starts_with("ok rhythm-status 0 1 128 "));
    assert_eq!(rows[7], "ok ok");
    assert!(dir.0.join("checkpoints/beat.rovehost").is_file());
}
