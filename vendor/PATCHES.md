# Changes to vendored third-party source

Everything under `vendor/` is used as published, with the fewest changes that
make it safe to run at any setting. Each change is listed so a re-sync can
reapply or drop it. (Airwindows has its own list in `airwindows/PATCHES.md`.)

- `eurorack/tides2/ramp/ramp_extractor.cc` (applied by `apply_vendor_patches` in
  `build.rs`, because `vendor/eurorack` is an upstream submodule and a fix made
  inside it can't be committed here): the loop that wraps
  `expected_phase` below 1 never terminates when `period` is 0, which makes the
  value infinite. That happens when a gate rises on the first sample after a
  reset, and it hung Stages' PLL oscillator on the audio thread. It is now
  `fmodf` with a finite check, identical for every finite value. Shared by
  Tides, Stages and anything else that uses the ramp extractor.
- `eurorack/stmlib/utils/random.h` and `random.cc` (applied by `patch_random` in
  `build.rs`): `stmlib::Random` is one process-wide generator, so parallel
  tests that render firmware engines (Beads grains, Plaits noise, Elements and
  Rings excitation) advanced each other's sequence and a preset near a peak
  limit passed or failed by scheduling. A switch `Random::SetPerThread(bool)`
  (off by default) gives each thread its own generator, all starting at 0x21.
  The shipped app never turns it on: its audio thread does the same load and
  store as before plus one predictable branch, and never touches the
  thread-local. Only tests call it (`src/test_rng.rs` through the two hooks at
  the end of `vendor/bridge/beads_bridge.cc`).
