use rove_runtime::{
    app_host::{Host, TimedStrike, MAX_PERCUSSION_STRIKES},
    author, builtins,
    cartridge_store::Store,
};
use rove_sdk::{percussion::Strike, TARGET};
use std::fs;

fn event(offset: usize, pan: f32) -> TimedStrike {
    TimedStrike {
        offset,
        strike: Strike {
            channel: 2,
            lane: 0,
            velocity: 1.0,
            semitones: 0.0,
            pan,
        },
    }
}

#[test]
fn scheduled_strike_has_exact_onset_and_preserves_full_block_meters() {
    let registry = builtins::registry().expect("registry");
    let package = author::compile(
        &registry,
        include_str!("../../../migration/foundry_spatial_kit.rovesource"),
    )
    .expect("compile");
    let dir = std::env::temp_dir().join(format!("rove-strikes-{}", std::process::id()));
    fs::create_dir(&dir).expect("directory");
    let store = Store::open(&dir).expect("store");
    store.install(&registry, &package).expect("install");
    let make = || {
        let mut host = Host::new().expect("host");
        let id = host
            .launch(&registry, &store, "foundry_spatial_kit", 1)
            .expect("launch");
        (host, id)
    };
    let (mut a, id) = make();
    let (mut b, other) = make();
    assert!(a.accepts_percussion(id));
    let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
    let (mut x, mut y) = (l, r);
    // Invalid event list must not advance the voice or touch output.
    l.fill(0.42);
    assert!(a
        .render_with_percussion(&mut l, &mut r, id, &[event(128, 0.0)])
        .is_err());
    assert_eq!(l, [0.42; 128]);
    assert!(a
        .render_with_percussion(&mut l, &mut r, id, &[event(40, 0.0), event(30, 0.0)])
        .is_err());
    assert!(a
        .render_with_percussion(
            &mut l,
            &mut r,
            id,
            &[event(0, 0.0); MAX_PERCUSSION_STRIKES + 1]
        )
        .is_err());
    assert!(a
        .render_with_percussion(&mut l, &mut r, id, &[event(0, f32::NAN)])
        .is_err());

    a.render_with_percussion(&mut l, &mut r, id, &[event(37, -1.0), event(95, 1.0)])
        .expect("render");
    assert_eq!(l[..37], [0.0; 37]);
    assert_eq!(r[..95], [0.0; 95]);
    assert!(l[37..95].iter().any(|v| v.abs() > 0.001));
    assert!(r[95..].iter().any(|v| v.abs() > 0.001));
    assert!(a.instances().next().expect("strip").6 > 0.001);

    b.render(&mut x[..37], &mut y[..37]).expect("lead-in");
    b.render_with_percussion(&mut x[37..95], &mut y[37..95], other, &[event(0, -1.0)])
        .expect("first");
    b.render_with_percussion(&mut x[95..], &mut y[95..], other, &[event(0, 1.0)])
        .expect("second");
    assert_eq!(l, x);
    assert_eq!(r, y);
    a.suspend(id).expect("suspend");
    assert!(!a.accepts_percussion(id));
    assert!(a
        .render_with_percussion(&mut l, &mut r, id, &[event(0, 0.0)])
        .is_err());
    fs::remove_dir_all(dir).expect("cleanup");
}
