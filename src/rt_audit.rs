//! Registry-wide real-time audit: every installed app's audio path, cold, idle (built, off screen)
//! and playing (a note held, ticked between blocks), must make no allocator call (alloc, free,
//! realloc) while it renders a block. The counting allocator is `studio::tests::alloc_guard`.
//!
//! Locks: the allocator hook cannot see a lock. The rule "no blocking lock on the audio thread" is
//! held by construction instead: `DeferredProcessor` only `try_lock`s, and the processors that
//! publish to the audio bus / mod bus `try_lock` too (reviewed with `grep -n "\.lock()" ` in each
//! `fn process`); a std `Mutex` that is locked for the first time inside `process` is primed when the
//! processor is built (see `Plaits`, `Warps`).

use crate::app::{App, Input};
use crate::apps::studio::tests::alloc_guard;
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::instances::tests::{held, TURN};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::NoteBus;
use crate::registry::manifest_contract_tests::test_context;
use crate::registry::Registry;
use std::rc::Rc;
use std::sync::Arc;

/// Apps whose audio path cannot be allocation free, with the reason. Empty unless truly unavoidable.
const EXEMPT: &[(&str, &str)] = &[];

/// `PORTAMAX_ALLOC_ONLY=<app>` runs one app, `PORTAMAX_ALLOC_TRACE=<n>` prints the backtrace of the first n
/// allocator calls of each block (debugging aid).
const FRAMES: usize = 512;

/// Blocks at the start of a phase that may still size scratch to the device's block (the size is only known once
/// a block arrives). After them an allocator call is a bug. Cold (nothing built) has no allowance.
const WARMUP: usize = 3;

fn block(name: &str, p: &mut dyn AudioProcessor, buf: &mut [f32]) -> usize {
    buf.fill(0.0);
    if let Some(n) = std::env::var("PORTAMAX_ALLOC_TRACE").ok().and_then(|v| v.parse().ok()) {
        eprintln!("TRACING {name}");
        alloc_guard::trace_next(n);
    }
    alloc_guard::count(|| p.process(buf, 2, 48_000.0)).1
}

#[test]
fn every_app_audio_path_is_allocation_free_cold_idle_and_playing() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
    let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| m.id != "oc").collect();
    let modbus = Arc::new(ModBus::new());
    let ctx = test_context(Arc::clone(&modbus));
    let notes = ctx.get::<NoteBus>();
    let _ = (ctx.get::<AudioBus>(), ctx.get::<MixerBus>());
    let registry = Rc::new(Registry::new(ctx));
    let mut apps = registry.build(&manifests);
    assert!(apps.len() > 60, "the registry built {} apps", apps.len());
    let mut procs: Vec<(String, Box<dyn AudioProcessor>)> = Vec::new();
    for (name, a) in apps.iter_mut() {
        if let Some(p) = a.audio_processor() {
            procs.push((name.clone(), p));
        }
    }
    let mut buf = vec![0.0f32; FRAMES * 2];
    let mut bad: Vec<String> = Vec::new();
    let only = std::env::var("PORTAMAX_ALLOC_ONLY").ok();
    let skip = |name: &str| only.as_deref().is_some_and(|o| o != name);
    let exempt = |name: &str| EXEMPT.iter().any(|(n, _)| *n == name);
    // Cold: nothing is built yet.
    for (name, p) in procs.iter_mut() {
        if skip(name) { continue; }
        let n: usize = (0..20).map(|_| block(name, p.as_mut(), &mut buf)).sum();
        if n > 0 && !exempt(name) {
            bad.push(format!("{name} (cold): {n} allocator calls in 20 blocks"));
        }
    }
    // Idle: built and entered once, then left, no key held.
    for (name, a) in apps.iter_mut() {
        a.on_enter();
        a.tick(&Input::default());
        a.on_exit();
    }
    for (name, p) in procs.iter_mut() {
        if skip(name) { continue; }
        let n: usize = (0..100).map(|i| { let c = block(name, p.as_mut(), &mut buf); if i < WARMUP { 0 } else { c } }).sum();
        if n > 0 && !exempt(name) {
            bad.push(format!("{name} (idle): {n} allocator calls in 100 blocks"));
        }
    }
    // Playing: on screen, a key held through the keyboard and through the note bus.
    for (name, a) in apps.iter_mut() {
        a.on_enter();
        if let Some(slot) = notes.instrument_index(name) {
            if let Some(inbox) = notes.inbox(slot) {
                inbox.note_on(60, 110);
            }
        }
        a.tick(&held(60));
    }
    for ((name, a), (_, p)) in apps.iter_mut().zip(procs.iter_mut()) {
        if skip(name) { continue; }
        let mut n = 0;
        for i in 0..200 {
            let c = block(name, p.as_mut(), &mut buf);
            if i >= WARMUP {
                n += c;
            }
            if i % 8 == 0 {
                a.tick(&held(60 + (i / 8 % 12) as u8));
                a.background_tick();
            }
        }
        if n > 0 && !exempt(name) {
            bad.push(format!("{name} (playing): {n} allocator calls in 200 blocks"));
        }
    }
    assert!(bad.is_empty(), "the audio thread allocates:\n{}", bad.join("\n"));
    for (n, why) in EXEMPT {
        assert!(!why.is_empty(), "{n} is exempt without a reason");
    }
}
