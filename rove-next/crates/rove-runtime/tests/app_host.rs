use rove_runtime::{
    app_host::{Error, Host, MAX_INSTANCES},
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    registry::Registry,
};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

static TEMP: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    path: PathBuf,
    registry: Registry,
    store: Store,
}
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rove-host-{}-{}",
            std::process::id(),
            TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).expect("directory");
        let registry = builtins::registry().expect("registry");
        let store = Store::open(&path).expect("store");
        for text in [
            include_str!("../../../cartridges/reference_poly.roveapp"),
            include_str!("../../../cartridges/graphic_poly.roveapp"),
            include_str!("../../../cartridges/adsr.roveapp"),
            include_str!("../../../cartridges/stereo_memory.roveapp"),
        ] {
            store
                .install(
                    &registry,
                    &Cartridge::decode(&registry, text).expect("package"),
                )
                .expect("install");
        }
        Self {
            path,
            registry,
            store,
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
const NOTE: NoteEvent = NoteEvent::On {
    channel: 0,
    key: 69,
    velocity: 127,
};
fn peak(host: &mut Host) -> f32 {
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    host.render(&mut l, &mut r).expect("render");
    l.iter().chain(&r).fold(0.0_f32, |p, v| p.max(v.abs()))
}

#[test]
fn focus_home_and_muting_do_not_stop_independent_engines() {
    let f = Fixture::new();
    let mut host = Host::new().expect("host");
    let a = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("a");
    let b = host
        .launch(&f.registry, &f.store, "graphic_poly", 1)
        .expect("b");
    host.note(a, NOTE).expect("note");
    assert_eq!(host.focus(), Some(b));
    assert!(peak(&mut host) > 0.01);
    host.home();
    assert!(peak(&mut host) > 0.01);
    host.strip(a, 0.6, true, false).expect("mute");
    assert_eq!(peak(&mut host), 0.0);
    let strip = host.instances().find(|row| row.0 == a).expect("strip");
    assert_eq!(strip.3, 0.6);
    assert!(strip.6 > 0.01);
    host.strip(a, 0.6, false, false).expect("unmute");
    assert!(peak(&mut host) > 0.01);
    host.strip(b, 1.0, false, true).expect("solo");
    assert_eq!(peak(&mut host), 0.0);
    host.strip(b, 1.0, false, false).expect("unsolo");
    host.note(b, NOTE).expect("note");
    host.set(&f.registry, a, "gain", 0.25).expect("set");
    host.action(&f.registry, b, "mute").expect("action");
    assert_eq!(host.state(a).expect("a").get("gain"), Some(0.25));
    assert_eq!(host.state(b).expect("b").get("gain"), Some(0.0));
    assert!(peak(&mut host) > 0.01);
    host.suspend(a).expect("suspend");
    assert!(matches!(host.note(a, NOTE), Err(Error::Suspended)));
    assert_eq!(peak(&mut host), 0.0);
    host.resume(&f.registry, a).expect("resume");
    assert_eq!(peak(&mut host), 0.0);
    host.note(a, NOTE).expect("note");
    // Compare the resumed voice to the actual reference engine, including
    // its 16-voice normalization, 5 ms attack and remembered 0.6 strip gain.
    let mut reference =
        rove_audio::reference_synth::ReferenceSynth::with_gain(0.25).expect("reference");
    reference.prepare(TARGET).expect("prepare");
    assert!(reference.note(NOTE));
    for _ in 0..4 {
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        reference.process(&mut l, &mut r);
        let expected = l.iter().chain(&r).fold(0.0_f32, |p, v| p.max(v.abs()));
        assert!(expected > 0.0);
        assert!((peak(&mut host) - expected * 0.6).abs() < 1e-6);
    }
    host.master(0.0).expect("master");
    assert_eq!(peak(&mut host), 0.0);
    host.close(a).expect("close");
    assert!(host.state(a).is_none());
    assert!(host.state(b).is_some());
}

#[test]
fn capacity_checkpoint_and_failed_edits_are_transactional() {
    let f = Fixture::new();
    let mut host = Host::new().expect("host");
    let a = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("a");
    host.set(&f.registry, a, "gain", 0.75).expect("gain");
    assert!(host.set(&f.registry, a, "gain", f32::NAN).is_err());
    let path = f.path.join("snapshot.rovepreset");
    host.checkpoint(a, &path).expect("save");
    assert!(host.checkpoint(a, &path).is_err());
    assert!(host
        .recover(&f.registry, &f.store, "graphic_poly", 1, &path)
        .is_err());
    assert_eq!(host.instances().count(), 1);
    let b = host
        .recover(&f.registry, &f.store, "reference_poly", 1, &path)
        .expect("recover");
    assert_ne!(a, b);
    assert_eq!(host.state(b).expect("state").get("gain"), Some(0.75));
    for _ in 2..MAX_INSTANCES {
        host.launch(&f.registry, &f.store, "reference_poly", 1)
            .expect("launch");
    }
    assert!(matches!(
        host.launch(&f.registry, &f.store, "reference_poly", 1),
        Err(Error::Capacity)
    ));
    host.close(a).expect("close");
    let next = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("new");
    assert!(next > b);
    assert!(host.set(&f.registry, a, "gain", 0.5).is_err());
    let mut l = [1.0; 129];
    let mut r = l;
    assert!(host.render(&mut l, &mut r).is_err());
    assert_eq!(l, [0.0; 129]);
    assert_eq!(r, l);
}

#[test]
fn operator_protocol_recovers_explicit_checkpoint_after_process_death() {
    let f = Fixture::new();
    let dir = f.path.join("checkpoints");
    let mut child = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .arg("host")
        .arg(&f.path)
        .arg(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("host");
    let mut input = child.stdin.take().expect("input");
    let mut output = BufReader::new(child.stdout.take().expect("output"));
    input
        .write_all(b"launch reference_poly 1\nset 0 gain 0.25\ncheckpoint 0 safe\n")
        .expect("requests");
    for expected in ["ok instance 0\n", "ok ok\n", "ok ok\n"] {
        let mut line = String::new();
        output.read_line(&mut line).expect("reply");
        assert_eq!(line, expected);
    }
    child.kill().expect("simulate worker death");
    child.wait().expect("reap");
    let mut recovered = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .arg("host")
        .arg(&f.path)
        .arg(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("host");
    recovered.stdin.take().expect("input").write_all(
        b"recover graphic_poly 1 safe\nrecover reference_poly 1 safe\nstate 0\nset 0 gain NaN\ncheckpoint 0 ../bad\nnote 0 69 127\nrender\nrender\nrender\nrender\nquit\n"
    ).expect("requests");
    let result = recovered.wait_with_output().expect("wait");
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).expect("reply");
    let rows: Vec<_> = text.lines().collect();
    assert!(rows[0].starts_with("error "));
    assert_eq!(rows[1], "ok instance 0");
    assert_eq!(rows[2], "ok state gain=0.25");
    assert!(rows[3].starts_with("error "));
    assert!(rows[4].starts_with("error "));
    assert_eq!(rows[5], "ok ok");
    assert!(
        rows[9]
            .strip_prefix("ok peak ")
            .expect("peak")
            .parse::<f32>()
            .expect("value")
            > 0.01
    );
}

#[test]
fn shared_performance_bus_layers_and_releases_without_following_focus() {
    let f = Fixture::new();
    let mut host = Host::new().expect("host");
    let a = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("a");
    let b = host
        .launch(&f.registry, &f.store, "graphic_poly", 1)
        .expect("b");
    let cv = host.launch(&f.registry, &f.store, "adsr", 1).expect("cv");
    assert!(host.performance_target(cv, true).is_err());
    host.performance_target(a, true).expect("route a");
    let mut notes = [0; 128];
    notes[69] = 100;
    host.performance_notes(notes).expect("play");
    host.home();
    assert!(peak(&mut host) > 0.01);
    host.performance_target(b, true).expect("layer b");
    peak(&mut host);
    assert!(host.instances().find(|row| row.0 == b).expect("b").6 > 0.0);
    notes[69] = 200;
    assert!(host.performance_notes(notes).is_err());
    notes[69] = 110;
    host.performance_notes(notes).expect("same pitch");
    host.performance_target(a, false).expect("release a");
    for _ in 0..100 {
        peak(&mut host);
    }
    assert_eq!(host.instances().find(|row| row.0 == a).expect("a").6, 0.0);
    assert!(host.instances().find(|row| row.0 == b).expect("b").6 > 0.01);
    host.performance_clear().expect("release bus");
    for _ in 0..100 {
        peak(&mut host);
    }
    assert_eq!(peak(&mut host), 0.0);
    host.suspend(b).expect("suspend");
    host.resume(&f.registry, b).expect("resume");
    assert_eq!(
        host.performance_routes().collect::<Vec<_>>(),
        vec![(a, false), (b, false)]
    );
    host.performance_target(b, true).expect("route");
    let saved = rove_runtime::app_host::snapshot::encode(&host).expect("save");
    let restored =
        rove_runtime::app_host::snapshot::decode(&f.registry, &f.store, &saved).expect("restore");
    assert!(restored.performance_routes().all(|(_, enabled)| !enabled));
}

#[test]
fn persistent_audio_patches_preserve_engines_and_restore_validated_topology() {
    let f = Fixture::new();
    let mut host = Host::new().expect("host");
    let synth = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("synth");
    let effect = host
        .launch(&f.registry, &f.store, "stereo_memory", 1)
        .expect("effect");
    let second = host
        .launch(&f.registry, &f.store, "stereo_memory", 1)
        .expect("second");
    host.set(&f.registry, effect, "p0", 0.0)
        .expect("no feedback");
    host.set(&f.registry, second, "p0", 0.0)
        .expect("no feedback");
    host.strip(synth, 0.0, false, false).expect("dry off");
    host.strip(effect, 0.0, false, false)
        .expect("first wet off");
    host.note(synth, NOTE).expect("held note");
    assert_eq!(peak(&mut host), 0.0);
    host.connect_audio(synth, effect).expect("send");
    host.connect_audio(effect, second).expect("chain");
    assert!(matches!(
        host.connect_audio(second, effect),
        Err(Error::PatchCycle)
    ));
    assert!(host.connect_audio(synth, effect).is_err());
    assert!(host.connect_audio(effect, synth).is_err());
    assert_eq!(host.audio_patches().count(), 2);
    // The existing held note continues through both effects.
    assert!(peak(&mut host) > 0.001);
    let saved = rove_runtime::app_host::snapshot::encode(&host).expect("save");
    assert!(saved.starts_with("ROVE-HOST 2\n"));
    let mut restored =
        rove_runtime::app_host::snapshot::decode(&f.registry, &f.store, &saved).expect("restore");
    assert_eq!(
        restored.audio_patches().collect::<Vec<_>>(),
        vec![(synth, effect), (effect, second)]
    );
    assert_eq!(peak(&mut restored), 0.0);
    restored.note(synth, NOTE).expect("restored note");
    assert!(peak(&mut restored) > 0.001);
    restored.suspend(synth).expect("suspend");
    assert_eq!(peak(&mut restored), 0.0);
    assert_eq!(restored.audio_patches().count(), 2);
    restored.close(effect).expect("close");
    assert_eq!(restored.audio_patches().count(), 0);
    let bad = saved.replace("patch 0 1\n", "patch 2 1\n");
    assert!(rove_runtime::app_host::snapshot::decode(&f.registry, &f.store, &bad).is_err());
    host.disconnect_audio(effect, second).expect("disconnect");
    assert_eq!(peak(&mut host), 0.0);
}

#[test]
fn modulation_changes_audio_without_overwriting_base_and_survives_checkpoint() {
    let f = Fixture::new();
    let mut host = Host::new().expect("host");
    let cv = host.launch(&f.registry, &f.store, "adsr", 1).expect("cv");
    let synth = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("synth");
    host.set(&f.registry, cv, "attack", 0.0).expect("attack");
    host.set(&f.registry, synth, "gain", 0.0).expect("base");
    assert!(host
        .connect_modulation(cv, "gate", synth, "gain", 1.0)
        .is_err());
    assert!(host
        .connect_modulation(cv, "envelope", synth, "gain", f32::NAN)
        .is_err());
    host.connect_modulation(cv, "envelope", synth, "gain", 1.0)
        .expect("route");
    assert!(host
        .connect_modulation(cv, "envelope", synth, "gain", -0.5)
        .is_err());
    // The base gain uses a five millisecond ramp. Let it settle before
    // starting the note; the modulation offset must not restart that ramp.
    for _ in 0..3 {
        peak(&mut host);
    }
    host.note(synth, NOTE).expect("note");
    assert_eq!(peak(&mut host), 0.0);
    host.signal(cv, "gate", 1.0).expect("gate");
    for _ in 0..20 {
        peak(&mut host);
    }
    assert!(host.modulation_value(cv, "envelope").expect("cv") > 0.1);
    assert!(peak(&mut host) > 0.001);
    assert_eq!(host.state(synth).expect("state").get("gain"), Some(0.0));
    let saved = rove_runtime::app_host::snapshot::encode(&host).expect("save");
    assert!(saved.starts_with("ROVE-HOST 3\n"));
    let restored =
        rove_runtime::app_host::snapshot::decode(&f.registry, &f.store, &saved).expect("restore");
    assert_eq!(restored.modulations(), host.modulations());
    assert_eq!(restored.modulation_value(cv, "envelope").expect("cv"), 0.0);
    let invalid = saved.replace(
        "modulation 0 envelope 1 gain 1\n",
        "modulation 0 gate 1 gain 1\n",
    );
    assert!(rove_runtime::app_host::snapshot::decode(&f.registry, &f.store, &invalid).is_err());
    host.disconnect_modulation(synth, "gain")
        .expect("disconnect");
    for _ in 0..100 {
        peak(&mut host);
    }
    assert_eq!(peak(&mut host), 0.0);
    host.connect_modulation(cv, "envelope", synth, "gain", 1.0)
        .expect("reconnect");
    host.close(cv).expect("close");
    assert!(host.modulations().is_empty());
}
