//! Deterministic randomness for tests that render firmware engines.
//!
//! The firmware's `stmlib::Random` is one generator for the whole process, so parallel tests advanced each other's
//! sequence and a preset near a peak limit passed or failed by scheduling. `isolate()` switches the generator to one per
//! thread (a patch applied by `build.rs`, see `vendor/PATCHES.md`); each thread's starts at the generator's own initial
//! value, and every test runs on its own thread, so a test's sound depends only on that test, never on what else is
//! running or in what order. Call it first in a render path, before the app is built, so the app's own set-up draws
//! come from the same sequence. The shipped app never calls it.
use std::sync::Once;

unsafe extern "C" {
    fn portamax_rng_per_thread(on: i32);
}

/// One generator per thread from now on. Safe to call from every test; only the first call does anything.
pub fn isolate() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe { portamax_rng_per_thread(1) });
}
