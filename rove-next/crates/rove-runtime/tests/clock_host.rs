use rove_runtime::{
    app_host::{Host, TimedNote},
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    clock_route::{Event, Route, CHANNEL},
};
use rove_sdk::midi::NoteEvent;
use rove_transport::external_clock::Message;
use std::{
    fs,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn clock_and_timed_notes_reach_only_selected_running_instruments() {
    let registry = builtins::registry().expect("registry");
    let path = std::env::temp_dir().join(format!(
        "rove-clock-host-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).expect("directory");
    let store = Store::open(&path).expect("store");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_analog-1.roveapp"),
    )
    .expect("package");
    store.install(&registry, &package).expect("install");
    let mut host = Host::new().expect("host");
    let a = host
        .launch(&registry, &store, "rove_analog", 1)
        .expect("first");
    let b = host
        .launch(&registry, &store, "rove_analog", 1)
        .expect("second");
    let mut route = Route::new(a, 60, 127, 6, 1000).expect("route");
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    route
        .render(
            &mut host,
            &mut l,
            &mut r,
            &[
                Event {
                    offset: 0,
                    message: Message::Start,
                },
                Event {
                    offset: 40,
                    message: Message::Clock,
                },
            ],
        )
        .expect("render");
    assert!(l[..40].iter().chain(&r[..40]).all(|s| *s == 0.0));
    assert!(l[40..].iter().chain(&r[40..]).any(|s| s.abs() > 0.0));
    assert_eq!(
        host.instances().find(|row| row.0 == b).expect("second").6,
        0.0
    );
    route.clear(&mut host).expect("clear");
    let note = NoteEvent::On {
        channel: CHANNEL,
        key: 64,
        velocity: 127,
    };
    let invalid = [
        TimedNote {
            offset: 0,
            target: b,
            note,
        },
        TimedNote {
            offset: 5,
            target: 999,
            note,
        },
    ];
    l.fill(0.25);
    r.fill(0.25);
    assert!(host.render_with_notes(&mut l, &mut r, &invalid).is_err());
    assert_eq!(l, [0.25; 128]);
    assert_eq!(r, [0.25; 128]);
    host.render_with_notes(&mut l, &mut r, &[])
        .expect("no notes");
    assert_eq!(
        host.instances().find(|row| row.0 == b).expect("second").6,
        0.0
    );
    host.render_with_notes(
        &mut l,
        &mut r,
        &[
            TimedNote {
                offset: 5,
                target: a,
                note,
            },
            TimedNote {
                offset: 30,
                target: b,
                note,
            },
        ],
    )
    .expect("both");
    assert!(host.instances().all(|row| row.6 > 0.0));
    drop(host);
    fs::remove_dir_all(path).expect("cleanup");
}
