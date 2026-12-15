use rove_runtime::{
    app_host::snapshot,
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    launcher_view::Orientation,
    registry::Registry,
    super_synth::{Error, Layer, Macro, SuperSynth},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
const PACKAGES: [&str; 7] = [
    include_str!("../../../cartridges/rove_modal-2.roveapp"),
    include_str!("../../../cartridges/rove_phase-1.roveapp"),
    include_str!("../../../cartridges/rove_string-1.roveapp"),
    include_str!("../../../cartridges/rove_texture-1.roveapp"),
    include_str!("../../../cartridges/rove_morph-1.roveapp"),
    include_str!("../../../cartridges/rove_spectral-1.roveapp"),
    include_str!("../../../cartridges/rove_super_envelope-1.roveapp"),
];

struct Fixture {
    path: PathBuf,
    registry: Registry,
    store: Store,
}

impl Fixture {
    fn new(count: usize) -> Self {
        let path = std::env::temp_dir().join(format!(
            "rove-super-synth-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).expect("directory");
        let registry = builtins::registry().expect("registry");
        let store = Store::open(&path).expect("store");
        for text in PACKAGES.into_iter().take(count) {
            let package = Cartridge::decode(&registry, text).expect("package");
            store.install(&registry, &package).expect("install");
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

#[test]
fn workspace_routes_macros_and_orientation() {
    let f = Fixture::new(7);
    let mut synth = SuperSynth::new(&f.registry, &f.store).expect("workspace");
    assert_eq!(synth.host().instances().count(), 7);
    assert_eq!(synth.host().audio_patches().count(), 5);
    assert_eq!(synth.host().modulations().len(), 2);
    let landscape = synth.view(Orientation::Landscape).expect("landscape");
    assert_eq!(
        (landscape.layout.width, landscape.layout.height),
        (1920, 1080)
    );
    assert_eq!(landscape.layers.len(), 3);
    assert_eq!(landscape.effects.len(), 3);
    assert_eq!(landscape.macros.len(), 8);
    assert_eq!(landscape.envelope.len(), 4);
    assert!(landscape.layers[0].enabled);
    assert!(!landscape.layers[1].enabled);
    assert!(!landscape.layers[2].enabled);
    synth
        .set_macro(&f.registry, Macro::Tone, 0.8)
        .expect("tone");
    assert_eq!(
        synth.host().state(0).expect("modal").get("brightness"),
        Some(0.8)
    );
    assert_eq!(
        synth.host().state(1).expect("phase").get("shape"),
        Some(0.8)
    );
    assert!(!synth.macro_value(Macro::Tone).expect("value").mixed);
    synth
        .set_control(&f.registry, 1, "shape", 0.2)
        .expect("shape");
    assert!(synth.macro_value(Macro::Tone).expect("value").mixed);
    assert!(matches!(
        synth.set_macro(&f.registry, Macro::Tone, f32::NAN),
        Err(Error::InvalidValue)
    ));
    assert_eq!(
        synth.host().state(0).expect("modal").get("brightness"),
        Some(0.8)
    );
    synth
        .set_layer_gain(&f.registry, Layer::String, 0.3)
        .expect("gain");
    synth.set_layer_enabled(Layer::Phase, true).expect("phase");
    synth
        .set_layer_enabled(Layer::String, true)
        .expect("string");
    let portrait = synth.view(Orientation::Portrait).expect("portrait");
    assert_eq!(
        (portrait.layout.width, portrait.layout.height),
        (1080, 1920)
    );
    assert!(portrait.layers.iter().all(|l| l.enabled));
    assert_eq!(portrait.layers[2].gain, 0.3);
}

#[test]
fn performance_and_recovery_preserve_settings_not_held_notes() {
    let f = Fixture::new(7);
    let mut synth = SuperSynth::new(&f.registry, &f.store).expect("workspace");
    synth.set_layer_enabled(Layer::Phase, true).expect("phase");
    synth
        .set_layer_enabled(Layer::String, true)
        .expect("string");
    synth
        .set_macro(&f.registry, Macro::Width, 0.8)
        .expect("width");
    let mut chord = [0; 128];
    chord[60] = 100;
    chord[64] = 100;
    chord[67] = 100;
    synth.notes(chord).expect("chord");
    let mut peak = 0.0_f32;
    for _ in 0..64 {
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        synth.render(&mut l, &mut r).expect("render");
        for &sample in l.iter().chain(&r) {
            assert!(sample.is_finite());
            peak = peak.max(sample.abs());
        }
    }
    assert!(peak > 0.0001);
    let view = synth.view(Orientation::Landscape).expect("view");
    assert!(view.envelope_level > 0.0);
    assert!(view.layers.iter().all(|l| l.peak > 0.0));
    let saved = synth.snapshot().expect("snapshot");
    synth.clear().expect("clear");
    let mut restored = SuperSynth::restore(&f.registry, &f.store, &saved).expect("restore");
    assert!(!restored.macro_value(Macro::Width).expect("width").mixed);
    assert_eq!(
        restored.macro_value(Macro::Width).expect("width").value,
        0.8
    );
    assert!(restored
        .host()
        .performance_routes()
        .all(|(_, enabled)| !enabled));
    for _ in 0..16 {
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        restored.render(&mut l, &mut r).expect("silent");
        assert_eq!(l, [0.0; 128]);
        assert_eq!(r, [0.0; 128]);
    }
    restored
        .set_layer_enabled(Layer::Phase, true)
        .expect("rearm");
    restored.notes(chord).expect("chord");
    let mut peak = 0.0_f32;
    for _ in 0..32 {
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        restored.render(&mut l, &mut r).expect("render");
        peak = l.iter().chain(&r).fold(peak, |p, v| p.max(v.abs()));
    }
    assert!(peak > 0.0001);
}

#[test]
fn missing_package_and_modified_topology_fail_closed() {
    let incomplete = Fixture::new(6);
    assert!(SuperSynth::new(&incomplete.registry, &incomplete.store).is_err());
    let f = Fixture::new(7);
    let synth = SuperSynth::new(&f.registry, &f.store).expect("workspace");
    let mut host = synth.into_host();
    host.disconnect_audio(3, 4).expect("disconnect");
    let altered = snapshot::encode(&host).expect("snapshot");
    assert!(matches!(
        SuperSynth::restore(&f.registry, &f.store, &altered),
        Err(Error::InvalidWorkspace)
    ));
}

#[test]
fn preview_stream_validates_snapshot_and_renders_layered_pcm() {
    use rove_runtime::{
        stream::{Pull, FRAMES, PACKET_BYTES},
        super_synth::stream::Stream,
    };

    let f = Fixture::new(7);
    let mut stream = Stream::new(&f.registry, &f.store).expect("stream");
    assert!(stream.inputs().iter().any(|c| c.id == "0.enabled"));
    assert!(stream.inputs().iter().any(|c| c.id == "master.level"));
    assert!(stream
        .command("block 60:100 0.brightness=0.9 1.enabled=0.5")
        .is_err());
    assert_eq!(
        stream
            .workspace()
            .host()
            .state(0)
            .expect("modal")
            .get("brightness"),
        Some(0.5)
    );
    assert!(stream
        .command("block - 0.brightness=0.2 0.brightness=0.3")
        .is_err());
    assert!(stream.command("block - macro.0=0.5").is_err());
    stream
        .command("block 60:100,64:100,67:100 1.enabled=1 2.enabled=1 0.brightness=0.8 1.shape=0.8")
        .expect("notes and fanout");
    assert!(stream
        .workspace()
        .host()
        .performance_routes()
        .all(|(_, enabled)| enabled));
    let mut packet = [0; PACKET_BYTES];
    let mut peak = 0.0_f32;
    for _ in 0..8 {
        stream.render(&mut packet).expect("render");
        assert_eq!(&packet[..4], b"ROV1");
        assert_eq!(packet[4..].len(), FRAMES * 12);
        let (frames, remainder) = packet[4..].as_chunks::<12>();
        assert!(remainder.is_empty());
        for frame in frames {
            let (fields, remainder) = frame[..8].as_chunks::<4>();
            assert!(remainder.is_empty());
            for field in fields {
                let v = f32::from_le_bytes(*field);
                assert!(v.is_finite());
                peak = peak.max(v.abs());
            }
        }
    }
    assert!(peak > 0.0001);
    stream
        .command("block - 1.enabled=0 2.enabled=0")
        .expect("release");
    assert_eq!(
        stream
            .workspace()
            .host()
            .performance_routes()
            .filter(|(_, enabled)| *enabled)
            .count(),
        1
    );
}

#[test]
fn preview_layer_switch_does_not_replay_stale_chord() {
    use rove_runtime::{
        stream::{Pull, PACKET_BYTES},
        super_synth::stream::Stream,
    };

    let f = Fixture::new(7);
    let mut stream = Stream::new(&f.registry, &f.store).expect("stream");
    stream.command("block 60:127").expect("modal note");
    let mut packet = [0; PACKET_BYTES];
    stream.render(&mut packet).expect("render");
    stream
        .command("block - 0.enabled=0 2.enabled=1 2.decay=0.5")
        .expect("switch and release");
    for _ in 0..4 {
        stream.render(&mut packet).expect("render");
        let string = stream
            .workspace()
            .host()
            .instances()
            .find(|row| row.0 == 2)
            .expect("string");
        assert_eq!(string.6, 0.0);
    }
    let inputs = stream.inputs();
    let decay = inputs.iter().find(|c| c.id == "2.decay").expect("decay");
    let actual = stream
        .workspace()
        .host()
        .state(2)
        .expect("state")
        .get("decay");
    assert_eq!(Some(decay.value), actual);
    assert_eq!(decay.normalized, 0.5);
    stream.command("block 67:127").expect("new string note");
    stream.render(&mut packet).expect("render");
    let string = stream
        .workspace()
        .host()
        .instances()
        .find(|row| row.0 == 2)
        .expect("string");
    assert!(string.6 > 0.0);
}

#[test]
fn recovery_rejects_hidden_mixer_state() {
    let f = Fixture::new(7);
    for (id, level, mute, solo) in [
        (5, 0.5, false, false),
        (5, 1.0, true, false),
        (0, 1.0, false, true),
    ] {
        let synth = SuperSynth::new(&f.registry, &f.store).expect("workspace");
        let mut host = synth.into_host();
        host.strip(id, level, mute, solo).expect("strip");
        let altered = snapshot::encode(&host).expect("snapshot");
        assert!(matches!(
            SuperSynth::restore(&f.registry, &f.store, &altered),
            Err(Error::InvalidWorkspace)
        ));
    }
    // A real workspace uses the master and engine gain, not hidden strips.
    let mut synth = SuperSynth::new(&f.registry, &f.store).expect("workspace");
    synth
        .set_layer_gain(&f.registry, Layer::Modal, 0.3)
        .expect("layer gain");
    synth
        .set_macro(&f.registry, Macro::Master, 0.4)
        .expect("master");
    let saved = synth.snapshot().expect("snapshot");
    let restored = SuperSynth::restore(&f.registry, &f.store, &saved).expect("restore");
    assert_eq!(restored.host().master_level(), 0.4);
    assert_eq!(
        restored.host().state(0).expect("modal").get("gain"),
        Some(0.3)
    );
}
