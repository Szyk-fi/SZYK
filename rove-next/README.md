# ROVE Next — harness-first architecture

Independent Rust workspace inside the existing repository. The legacy ROVE remains the reference implementation and is not modified by this workspace.

Target: RK3588S2 Linux, 8 GiB LPDDR5, 1920 × 1080 at 60 Hz, initial audio contract 48 kHz / 128 frames. macOS is a development platform, not the hardware acceptance platform.

Run `python3 harness/check.py full` from this directory. The native macOS development lab opens audio through the system frameworks and supports live cartridges, a persistent session, arrangements and Cartridge Studio. See [the lab guide](simulator/macos/README.md), [manual acceptance](simulator/macos/ACCEPTANCE.md) and [current roadmap](ROADMAP.md). The target Linux device service and production Slint compositor are not implemented.

Migration rules: preserve all application features, presets and existing regression specifications. Port engines behind adapters, not wholesale rewrites. No production cutover until feature parity, real-time safety and target hardware performance are demonstrated. Keep the existing build operational.

See ARCHITECTURE.md for contracts, stages and acceptance criteria.
