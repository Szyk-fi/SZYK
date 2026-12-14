//! Offline adapter probe. No hardware backend or wall-clock pacing.
use rove_runtime::{
    app_host::snapshot, audio_timing::RenderTiming, cartridge_store::Store,
    pcm_queue::PcmQueue, registry::Registry,
};
use rove_sdk::{midi::NoteEvent, TARGET};
use std::{path::Path, time::Instant};

pub const USAGE: &str = "audio-probe STORE SESSION.rovehost BLOCKS [NOTE_INSTANCE]";

fn error(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}

pub fn run(registry: &Registry, args: &[String]) -> Result<(), String> {
    let (store, session, blocks, note) = match args {
        [store, session, blocks] => (store, session, blocks, None),
        [store, session, blocks, note] => (store, session, blocks, Some(note)),
        _ => return Err(USAGE.into()),
    };
    let blocks: usize = blocks.parse().map_err(error)?;
    if !(1..=100_000).contains(&blocks) {
        return Err("blocks must be 1..=100000".into());
    }
    let store = Store::open(Path::new(store)).map_err(error)?;
    let mut host = snapshot::load(registry, &store, Path::new(session)).map_err(error)?;
    if let Some(note) = note {
        host.note(
            note.parse().map_err(error)?,
            NoteEvent::On {
                channel: 0,
                key: 69,
                velocity: 100,
            },
        )
        .map_err(error)?;
    }
    let mut timing = RenderTiming::default();
    let mut queue = PcmQueue::default();
    let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
    let (mut sink_l, mut sink_r) = ([0.0; 64], [0.0; 64]);
    let mut peak = 0.0_f32;
    for _ in 0..blocks {
        let start = Instant::now();
        host.render(&mut l, &mut r).map_err(error)?;
        timing.record(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
        queue.push(&l, &r).map_err(error)?;
        for _ in 0..2 {
            queue.pull(&mut sink_l, &mut sink_r).map_err(error)?;
            for v in sink_l.iter().chain(&sink_r) {
                peak = peak.max(v.abs());
            }
        }
    }
    let q = queue.stats();
    println!("{}", timing.reply());
    println!(
        "offline-queue pushed {} delivered {} silent {} underruns {} overruns {} high-water {} peak {}",
        q.pushed, q.delivered, q.silent, q.underruns, q.overruns, q.high_water, peak
    );
    Ok(())
}
