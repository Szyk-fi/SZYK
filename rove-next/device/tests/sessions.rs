//! Sessions of 5, 20, 50 and 100 running apps: they build, every app stays
//! alive, the audio stays finite, and the render time per block is reported
//! (`cargo test --release --test sessions -- --nocapture` for real numbers).
use rove_device::{
    catalog,
    session_gen::{plan, Step},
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

fn build(worker: &mut Worker, n: usize) -> Vec<u64> {
    let steps = plan(&worker.snapshot().catalog, n);
    let mut ids = Vec::new();
    for step in steps {
        match step {
            Step::Add(id, release) => {
                worker.apply(Command::Add {
                    id: id.clone(),
                    release,
                });
                let snap = worker.snapshot();
                assert!(snap.error.is_none(), "add {id}: {:?}", snap.error);
                ids.push(
                    snap.modules
                        .iter()
                        .find(|m| m.selected)
                        .expect("selected")
                        .id,
                );
            }
            Step::Chain(a, b) => {
                worker.apply(Command::Link {
                    from: ids[a],
                    to: ids[b],
                    control: None,
                    output: None,
                });
                assert!(
                    worker.snapshot().error.is_none(),
                    "{:?}",
                    worker.snapshot().error
                );
            }
            Step::Modulate(a, b) => {
                let snap = worker.snapshot();
                let to = snap
                    .modules
                    .iter()
                    .find(|m| m.id == ids[b])
                    .expect("target");
                let Some((key, _)) = to.targets.first() else {
                    continue;
                };
                worker.apply(Command::Link {
                    from: ids[a],
                    to: ids[b],
                    control: Some(key.clone()),
                    output: None,
                });
                assert!(
                    worker.snapshot().error.is_none(),
                    "{:?}",
                    worker.snapshot().error
                );
            }
        }
    }
    ids
}

#[test]
fn sessions_of_5_20_50_and_100_apps_run() {
    for n in [5, 20, 50, 100] {
        let mut w = worker(&n.to_string());
        let ids = build(&mut w, n);
        assert_eq!(ids.len(), n);
        assert_eq!(w.snapshot().modules.len(), n);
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
