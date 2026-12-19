//! Sessions of 5, 20, 50 and 100 running apps: they build, every app stays
//! alive, the audio stays finite, and the render time per block is reported
//! (`cargo test --release --test sessions -- --nocapture` for real numbers).
use rove_device::{
    catalog,
    worker::{Command, Options, Worker},
    BLOCK,
};
use std::{path::PathBuf, time::Instant};

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-sessions-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(rove_device::sets::dir(&store));
    Worker::new(&Options {
        store,
        seed_from: Some(catalog::bundled_dir()),
        start_apps: Vec::new(),
    })
    .expect("worker")
}

#[test]
fn sessions_of_5_20_50_and_100_apps_run() {
    for n in [5, 20, 50, 100] {
        let mut w = worker(&n.to_string());
        w.apply(Command::Session(n));
        let snap = w.snapshot();
        assert!(snap.error.is_none(), "{:?}", snap.error);
        assert_eq!(snap.modules.len(), n);
        assert!(
            snap.modules.iter().any(|m| m.selected),
            "something is on stage"
        );
        assert!(snap.cables.iter().any(|c| c.kind == "audio"));
        if n >= 5 {
            assert!(
                snap.cables.iter().any(|c| c.kind == "mod"),
                "{n} apps have a modulator cable"
            );
        }
        for key in [48u8, 52, 55] {
            w.apply(Command::NoteOn { key, velocity: 100 });
        }
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        let (mut worst, mut total) = (0u128, 0u128);
        let blocks = 150;
        for _ in 0..blocks {
            let t = Instant::now();
            w.render(&mut l, &mut r);
            let us = t.elapsed().as_micros();
            worst = worst.max(us);
            total += us;
            assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        }
        let snap = w.snapshot();
        assert!(snap.error.is_none(), "{:?}", snap.error);
        println!(
            "{n:>3} apps: {} chains, {} cables, render mean {} us, worst {} us (block {} us)",
            snap.chains.len(),
            snap.cables.len(),
            total / blocks,
            worst,
            BLOCK as u128 * 1_000_000 / 48_000
        );
    }
}
