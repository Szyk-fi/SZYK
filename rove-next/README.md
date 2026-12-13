# ROVE Next — harness-first architecture

Independent Rust workspace inside the existing repository. The legacy ROVE remains the reference implementation and is not modified by this workspace.

Target: RK3588S2 Linux, 8 GiB LPDDR5, 1920 × 1080 at 60 Hz, initial audio contract 48 kHz / 128 frames. macOS is a development platform, not the hardware acceptance platform.

Run `python3 harness/check.py` from this directory. The initial core is dependency-free and does not yet open audio hardware or render a UI.

Migration rules: preserve all application features, presets and existing regression specifications. Port engines behind adapters, not wholesale rewrites. No production cutover until feature parity, real-time safety and target hardware performance are demonstrated. Keep the existing build operational.

See ARCHITECTURE.md for contracts, stages and acceptance criteria.
