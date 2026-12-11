# ROVE BB simulator target and view modes

The source of truth is `profiles/rove_bb.toml`, read by `src/target_profile.rs`. The current custom board is still on HOLD. The RK3588S2 CPU/GPU clocks/capabilities are design limits, not guaranteed sustained clocks. 8 GiB LPDDR5 is the planned ROVE configuration, not a statement about every ROCK 5C revision. See https://docs.radxa.com/en/rock5/rock5c/getting-started/introduction and https://radxa.com/products/rock5/5c/. The display, enclosure and control dimensions come from the BB hardware handoff. 60 FPS and 48 kHz/128 frames are test budgets; actual panel refresh and audio settings are unqualified.

## Launch choices
```sh
cargo run --release --example slint_home_live -- --view compact
cargo run --release --example slint_home_live -- --view large
cargo run --release --example slint_home_live -- --view pixel-perfect
cargo run --release --example slint_home_live -- --view fullscreen
cargo run --release --example slint_home_live -- --view device
cargo run --release --example slint_home_live -- --target-specs
```
Compact = 960x540 physical (1x), Large = 1440x810 (1.5x), Pixel-perfect = 1920x1080 (2x); all request 960x540 logical so the layout is not reflowed merely by changing viewing size. Fullscreen uses the host display, preserves 16:9 panel fitting, and is not guaranteed pixel-perfect. Device shows the nominal body and compatibility inputs. The existing --rk3588 and --rk3588-panel flags alias Device and Pixel-perfect. No arguments = Pixel-perfect in the unified main viewer. Use --legacy for the legacy preview. The host may constrain the requested sizes; the console reports actual size and scale. The choices are launch-time, not live DPI switches.

## What this simulates
Native desktop execution with target geometry, scene-size limits and engineering budgets. CPU core microarchitecture, Mali GPU throughput, actual unified-memory bandwidth, 8 GiB RAM limit, battery and thermal throttling are not emulated or enforced on macOS. No host FPS is a claimed RK3588 FPS. For meaningful results, run identical workloads on RK3588S2 Linux with the correct driver and hardware. Hardware ports and audio clocking are still subject to the BB hold. Native compilation and on-device verification are pending.
