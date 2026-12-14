use rove_runtime::{app_host::Host, author, builtins, cartridge_store::Store};
use rove_sdk::{midi::NoteEvent, TARGET};
use std::fs;

#[test]
fn partial_foundry_is_a_real_exportable_playable_cartridge() {
    let registry = builtins::registry().expect("registry");
    let source = include_str!("../../../migration/foundry_sources.rovesource");
    let package = author::compile(&registry, source).expect("compile");
    let report = author::test(&registry, &package).expect("independent audition");
    assert!(report.peak > 0.01);
    let dir = std::env::temp_dir().join(format!("rove-foundry-{}", std::process::id()));
    fs::create_dir(&dir).expect("directory");
    let store = Store::open(&dir).expect("store");
    store.install(&registry, &package).expect("install");
    let mut host = Host::new().expect("host");
    let id = host
        .launch(&registry, &store, "foundry_sources_preview", 1)
        .expect("launch");
    host.note(
        id,
        NoteEvent::On {
            channel: 0,
            key: 36,
            velocity: 127,
        },
    )
    .expect("hit");
    let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
    host.render(&mut l, &mut r).expect("render");
    assert!(l.iter().any(|v| v.abs() > 0.001));
    assert_eq!(l, r);
    fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn independent_lane_kit_authoring_exposes_every_control_and_preserves_old_schema() {
    let registry = builtins::registry().expect("registry");
    let old = registry.defaults("foundry_sources").expect("old");
    assert_eq!(old.descriptor().controls.len(), 13);
    let source = include_str!("../../../migration/foundry_lane_kit.rovesource");
    let package = author::compile(&registry, source).expect("compile");
    assert_eq!(package.launch().descriptor().controls.len(), 81);
    assert_eq!(package.ui().expect("ui").pages().len(), 9);
    assert!(author::test(&registry, &package).expect("audition").peak > 0.01);
}

#[test]
fn spatial_kit_exposes_all_controls_without_replacing_prior_schemas() {
    let registry = builtins::registry().expect("registry");
    let package = author::compile(
        &registry,
        include_str!("../../../migration/foundry_spatial_kit.rovesource"),
    )
    .expect("compile");
    assert_eq!(package.launch().descriptor().controls.len(), 103);
    assert_eq!(package.ui().expect("ui").pages().len(), 10);
    assert!(author::test(&registry, &package).expect("audition").peak > 0.01);
}

#[test]
fn spatial_live_controls_do_not_reset_running_percussion() {
    let registry = builtins::registry().expect("registry");
    let package = author::compile(
        &registry,
        include_str!("../../../migration/foundry_spatial_kit.rovesource"),
    )
    .expect("compile");
    let dir = std::env::temp_dir().join(format!("rove-foundry-live-{}", std::process::id()));
    fs::create_dir(&dir).expect("directory");
    let store = Store::open(&dir).expect("store");
    store.install(&registry, &package).expect("install");
    let mut host = Host::new().expect("host");
    let id = host
        .launch(&registry, &store, "foundry_spatial_kit", 1)
        .expect("launch");
    host.set(&registry, id, "l1_send", 0.8).expect("send");
    host.note(
        id,
        NoteEvent::On {
            channel: 0,
            key: 36,
            velocity: 127,
        },
    )
    .expect("hit");
    let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
    host.render(&mut l, &mut r).expect("initial");
    for (key, value) in [
        ("decay", 0.9),
        ("tone", 0.2),
        ("space", 0.8),
        ("reso_fb", 0.7),
    ] {
        host.set(&registry, id, key, value).expect("live");
        host.render(&mut l, &mut r).expect("tail");
        assert!(l.iter().any(|v| v.abs() > 0.0001));
    }
    fs::remove_dir_all(dir).expect("cleanup");
}
