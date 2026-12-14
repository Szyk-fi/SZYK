use rove_runtime::{
    builtins,
    cartridge::{Cartridge, Icon},
    cartridge_store::Store,
    launcher::{Error, Launcher, Status},
    launcher_view::{self, Orientation},
    registry::Registry,
};
use rove_sdk::midi::NoteEvent;
use std::{
    fs,
    path::PathBuf,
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
            "rove-launcher-{}-{}",
            std::process::id(),
            TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).expect("directory");
        let registry = builtins::registry().expect("registry");
        let store = Store::open(&path).expect("store");
        for text in [
            include_str!("../../../cartridges/reference_poly.roveapp"),
            include_str!("../../../cartridges/adsr.roveapp"),
            include_str!("../../../cartridges/stereo_delay.roveapp"),
            include_str!("../../../cartridges/stereo_reverb.roveapp"),
        ] {
            let package = Cartridge::decode(&registry, text).expect("cartridge");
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

const NOTE: NoteEvent = NoteEvent::On {
    channel: 0,
    key: 69,
    velocity: 127,
};

#[test]
fn foreground_switch_parks_state_and_resume_rebuilds_without_held_notes() {
    let f = Fixture::new();
    let mut host = Launcher::new(rove_sdk::TARGET);
    let a = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("launch");
    host.set_control(&f.registry, a, "gain", 0.8).expect("gain");
    host.note(NOTE).expect("note");
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    host.process(&mut l, &mut r).expect("process");
    assert!(l.iter().any(|v| v.abs() > 0.01));
    assert_eq!(l, r);
    let b = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("launch");
    assert_ne!(a, b);
    assert_eq!(host.state(b).expect("state").get("gain"), Some(0.5));
    assert_eq!(host.state(a).expect("state").get("gain"), Some(0.8));
    assert_eq!(
        host.instances().map(|(_, _, s)| s).collect::<Vec<_>>(),
        [Status::Suspended, Status::Foreground]
    );
    host.focus(&f.registry, a).expect("focus");
    host.process(&mut l, &mut r).expect("process");
    assert_eq!(l, [0.0; 128]);
    host.home();
    l.fill(1.0);
    r.fill(1.0);
    host.process(&mut l, &mut r).expect("home");
    assert_eq!(l, [0.0; 128]);
    assert_eq!(r, l);
    assert!(matches!(host.note(NOTE), Err(Error::NoForeground)));
    let saved = host.close(a).expect("close");
    assert_eq!(saved.get("gain"), Some(0.8));
    assert!(host.state(a).is_none());
    assert!(host.state(b).is_some());
}

#[test]
fn rejected_changes_preserve_foreground_and_factory_reset_is_cartridge_specific() {
    let f = Fixture::new();
    let mut custom = f.registry.defaults("reference_poly").expect("state");
    custom.set("gain", 0.25).expect("gain");
    let package = Cartridge::new("custom", 1, "Custom", Icon::Synth, custom).expect("package");
    f.store.install(&f.registry, &package).expect("install");
    let mut host = Launcher::new(rove_sdk::TARGET);
    let id = host
        .launch(&f.registry, &f.store, "custom", 1)
        .expect("launch");
    assert!(host.launch(&f.registry, &f.store, "missing", 1).is_err());
    assert!(host.focus(&f.registry, 999).is_err());
    assert!(host.set_control(&f.registry, id, "gain", f32::NAN).is_err());
    assert_eq!(host.foreground(), Some(id));
    assert_eq!(host.state(id).expect("state").get("gain"), Some(0.25));
    host.set_control(&f.registry, id, "gain", 0.9)
        .expect("gain");
    host.reset(&f.registry, id).expect("reset");
    assert_eq!(host.state(id).expect("state").get("gain"), Some(0.25));
    let (mut l, mut r) = ([1.0; 129], [1.0; 129]);
    assert!(host.process(&mut l, &mut r).is_err());
    assert_eq!(l, [0.0; 129]);
    assert_eq!(r, l);
}

#[test]
fn signal_and_effect_preview_use_real_processors() {
    let f = Fixture::new();
    let mut host = Launcher::new(rove_sdk::TARGET);
    let id = host
        .launch(&f.registry, &f.store, "adsr", 1)
        .expect("launch");
    host.set_control(&f.registry, id, "attack", 0.0)
        .expect("attack");
    assert!(host.signal_input("gate", 0.5).is_err());
    host.signal_input("gate", 1.0).expect("gate");
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    host.process(&mut l, &mut r).expect("envelope");
    assert!(host.signal_output("envelope").expect("level") > 0.9);
    assert_eq!(l, [0.0; 128]);
    let fx = host
        .launch(&f.registry, &f.store, "stereo_reverb", 1)
        .expect("reverb");
    host.set_control(&f.registry, fx, "decay_seconds", 1.5)
        .expect("prepare change");
    assert_eq!(
        host.state(fx).expect("state").get("decay_seconds"),
        Some(1.5)
    );
    l.fill(0.5);
    r.fill(-0.5);
    host.process(&mut l, &mut r).expect("effect");
    assert!(l.iter().all(|v| (*v - 0.3).abs() < 1e-6));
    assert!(r.iter().all(|v| (*v + 0.3).abs() < 1e-6));
    assert!(host.signal_output("envelope").is_err());
}

#[test]
fn launcher_models_discover_latest_release_and_show_current_controls() {
    let f = Fixture::new();
    let old = f
        .store
        .get(&f.registry, "reference_poly", 1)
        .expect("package");
    let new = Cartridge::new(old.id(), 2, "New Poly", old.icon(), old.launch()).expect("release");
    f.store.install(&f.registry, &new).expect("install");
    let tiles = launcher_view::home_tiles(&f.store, &f.registry).expect("tiles");
    assert_eq!(tiles.len(), 4);
    assert_eq!(
        tiles
            .iter()
            .find(|t| t.id == "reference_poly")
            .expect("tile")
            .release,
        2
    );
    assert_eq!(Orientation::Landscape.dimensions(), (1920, 1080));
    assert_eq!(Orientation::Portrait.dimensions(), (1080, 1920));
    let mut host = Launcher::new(rove_sdk::TARGET);
    let id = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("older release");
    host.set_control(&f.registry, id, "gain", 0.25)
        .expect("gain");
    let controls = launcher_view::controls(host.state(id).expect("state"));
    assert_eq!(controls[0].normalized, 0.25);
    assert_eq!(launcher_view::open_tiles(&host)[0].cartridge.release, 1);
    host.home();
    assert_eq!(
        launcher_view::open_tiles(&host)[0].status,
        Status::Suspended
    );
}
