use rove_runtime::{
    app_host::{snapshot, Host},
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    launcher_view::{home_tiles, Orientation},
    mobile_shell::{Error, Shell},
    registry::Registry,
};
use std::{fs, path::PathBuf};

struct Fixture {
    path: PathBuf,
    registry: Registry,
    store: Store,
}

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("rove-modal-host-{}", std::process::id()));
        fs::create_dir(&path).expect("directory");
        let registry = builtins::registry().expect("registry");
        let store = Store::open(&path).expect("store");
        for text in [
            include_str!("../../../cartridges/rove_modal-1.roveapp"),
            include_str!("../../../cartridges/rove_modal-2.roveapp"),
        ] {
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

fn peak(host: &mut Host) -> f32 {
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    host.render(&mut l, &mut r).expect("render");
    assert!(l.iter().chain(&r).all(|x| x.is_finite()));
    l.iter().chain(&r).fold(0.0_f32, |p, v| p.max(v.abs()))
}

#[test]
fn modal_release_discovery_visual_controls_performance_and_recovery() {
    let f = Fixture::new();
    let tiles = home_tiles(&f.store, &f.registry).expect("tiles");
    assert_eq!(tiles.len(), 1);
    assert_eq!(tiles[0].release, 2);
    let package = f.store.get(&f.registry, "rove_modal", 2).expect("package");
    let ui = package.ui().expect("ui");
    assert_eq!(ui.artwork().iter().filter(|s| s.reactive()).count(), 9);
    assert_eq!(ui.theme().expect("theme").key(), "amber");

    let mut host = Host::new().expect("host");
    let a = host
        .launch(&f.registry, &f.store, "rove_modal", 2)
        .expect("a");
    let b = host
        .launch(&f.registry, &f.store, "rove_modal", 1)
        .expect("b");
    let mut shell = Shell::new(Orientation::Landscape);
    shell.show(&mut host, a).expect("focus");
    let view = shell.snapshot(&host).expect("view");
    assert_eq!((view.layout.width, view.layout.height), (1920, 1080));
    assert_eq!(view.visible().len(), 4);
    assert_eq!(view.visible()[0].id, "model");
    shell
        .control(&mut host, &f.registry, view.generation, 0, 1.0)
        .expect("air");
    shell
        .control(&mut host, &f.registry, view.generation, 1, 0.25)
        .expect("brightness");
    let art = shell.visual(&host).expect("visual");
    assert!(art.contains("model=1"));
    assert!(art.contains("brightness=0.25"));
    assert!(art.contains("fft:320"));
    shell.orient(Orientation::Portrait);
    assert!(matches!(
        shell.control(&mut host, &f.registry, view.generation, 1, 0.9),
        Err(Error::Stale)
    ));
    let portrait = shell.snapshot(&host).expect("portrait");
    assert_eq!(
        (portrait.layout.width, portrait.layout.height),
        (1080, 1920)
    );
    assert_eq!(host.state(b).expect("b").get("model"), Some(0.0));

    host.performance_target(a, true).expect("route");
    let mut notes = [0; 128];
    notes[60..70].fill(100);
    host.performance_notes(notes).expect("over-capacity chord");
    assert!(host
        .performance_routes()
        .any(|(id, enabled)| id == a && enabled));
    shell.home(&mut host);
    let mut loudest = 0.0_f32;
    for _ in 0..16 {
        loudest = loudest.max(peak(&mut host));
    }
    assert!(loudest > 0.0001);
    assert_eq!(host.instances().find(|row| row.0 == b).expect("b").6, 0.0);
    host.performance_clear().expect("release");
    for _ in 0..76 {
        peak(&mut host);
    }
    assert_eq!(peak(&mut host), 0.0);
    let saved = snapshot::encode(&host).expect("snapshot");
    let mut recovered = snapshot::decode(&f.registry, &f.store, &saved).expect("recover");
    assert_eq!(recovered.state(a).expect("a").get("model"), Some(2.0));
    assert_eq!(recovered.state(a).expect("a").get("brightness"), Some(0.25));
    assert_eq!(recovered.state(b).expect("b").get("model"), Some(0.0));
    assert!(recovered.performance_routes().all(|(_, enabled)| !enabled));
    assert_eq!(peak(&mut recovered), 0.0);
    recovered.performance_target(a, true).expect("route again");
    recovered.performance_notes(notes).expect("chord");
    assert!(peak(&mut recovered) > 0.0001);
}
