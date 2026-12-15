use rove_runtime::{
    app_host::Host,
    builtins,
    cartridge_store::{read_package, Store},
    external_sequence::Route,
};
use rove_transport::{
    external_clock::Message,
    sequencer::{ClockEvent, Pattern, Step},
};
use std::{fs, path::Path};

#[test]
fn external_lanes_render_through_existing_host_and_clear_owned_notes() {
    let registry = builtins::registry().expect("registry");
    let path = std::env::temp_dir().join(format!("rove-external-sequence-{}", std::process::id()));
    fs::create_dir(&path).expect("directory");
    let store = Store::open(&path).expect("store");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cartridges");
    let package = read_package(&registry, &root.join("rove_analog-1.roveapp")).expect("package");
    store.install(&registry, &package).expect("install");
    let mut host = Host::new().expect("host");
    let id = host
        .launch(&registry, &store, package.id(), 1)
        .expect("launch");
    let mut pattern = Pattern::default();
    for lane in pattern.lanes.iter_mut().take(2) {
        lane.steps[0] = Step {
            velocity: 100,
            probability: 100,
        };
    }
    let mut targets = [None; 8];
    targets[0] = Some(id);
    targets[1] = Some(id);
    let mut route = Route::new(pattern, targets).expect("route");
    let mut l = [0.0; 128];
    let mut r = l;
    let events = [
        ClockEvent {
            offset: 0,
            message: Message::Start,
        },
        ClockEvent {
            offset: 40,
            message: Message::Clock,
        },
    ];
    route
        .render(&mut host, &mut l, &mut r, &events)
        .expect("render");
    assert_eq!(route.status().expect("status").ticks, 1);
    let mut peak = 0.0_f32;
    for _ in 0..16 {
        route.render(&mut host, &mut l, &mut r, &[]).expect("audio");
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        peak = l.iter().chain(&r).fold(peak, |p, s| p.max(s.abs()));
    }
    assert!(peak > 0.0);
    route.clear(&mut host).expect("clear");
    assert!(!route.status().expect("stopped").running);
    host.suspend(id).expect("suspend");
    let before = route.status();
    assert!(route.render(&mut host, &mut l, &mut r, &events).is_err());
    assert_eq!(route.status(), before);
    drop(host);
    fs::remove_dir_all(path).expect("cleanup");
}
