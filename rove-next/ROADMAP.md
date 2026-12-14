# ROVE Next — project timeline and acceptance gates

Updated 2026-12-14. This is a planning estimate, not a delivery commitment. The timeline assumes a small project team (primarily one owner plus agent-assisted development), sustained work, owner approval of dependency changes, access to a Mac and later a representative RK3588S2 board. PCB/enclosure production and funding schedules are separate dependencies, not yet estimated here. Ranges overlap only where work can genuinely proceed independently. Re-estimate after each acceptance gate; do not infer completion percentage from test count.

## Current baseline

Last fully verified revision before UI 4: a17140c8bd0328b98a6f333af03080c3c87c4291, Actions run 49264626198, 126 Linux / 130 macOS tests passed, zero failures or ignored tests. Next branch gpt/rove-next; legacy application unchanged. UI 4 reactive artwork is the current increment and requires its own CI result. Native Mac Cartridge Lab is a development preview, not production Slint or embedded Linux. Four trusted DSP engines; eight starter packages with UI 4 (variants are not additional engines). Legacy migration parity not yet demonstrated. Existing App Maker GUI is separate; Next contains its own authoring studio.

| Milestone | Target window (estimated) | Exit gate |
|---|---|---|
| M0 — Core/SDK and harness | achieved by Dec 2026 (initial scope) | Rust boundaries, graph/routing tests, bounded events, allocator checks |
| M1 — Interactive desktop cartridge lab | Dec 2026–Jan 2027 | Launch on owner's Mac; audible synth/effects, MIDI hot unplug, preset/arrangement round-trip, author/export/import, portrait/landscape interaction; fix regressions |
| M2 — Production shell and app ABI | Jan–Mar 2027 | Reviewed Slint dependency/lockfile, mobile launcher, bottom page strip, touch/encoder routing, app lifecycle, independent UI/DSP state, capability-scoped executable strategy and resource tests |
| M3 — Real-time host and graphics | Feb–Apr 2027 | Linux audio/MIDI adapter, safe graph changes with bounded handoff/de-click, GPU compositor/asset/shader budget, audio-reactive graphics, measured latency and frame pacing on representative hardware |
| M4 — Vertical slices and App Maker | Mar–Jun 2027 | Mixer, Plaits, Sampler, Foundry, Super Synth, DJ and Liquid Light each pass feature/DSP/UX parity gates against legacy; authoring sandbox and exported packages run without main OS rebuild where supported |
| M5 — Remaining catalog migration | Jun–Oct 2027 or later | Inventory actual legacy app count; each migrated app has reference tests, control/preset parity, icon, both orientations, measured resource limits; no silent feature loss |
| M6 — Hardware integration and beta | Aug–Dec 2027 or later | Production board bring-up, battery/thermal/storage/IO, ALSA/DRM/KMS, sustained workloads, crash recovery, signed update and rollback, release candidate |
| M7 — Production release | 2028 planning placeholder, not a launch date | Manufacturing readiness, compliance, external beta, reproducible production build, support and recovery procedures |

## Next work in dependency order

1. Run actual Mac lab and record usability, sound, hot-unplug and latency; fix any issues. CI SDK type checking is not a GUI test.
2. Owner review of Slint and any additional sandbox/runtime dependencies. Do not circumvent protected manifests or quality policy.
3. Production Slint compositor and target layout tests. Bound graphics, separate UI from real-time audio, and preserve cartridge-defined pages and identity.
4. Real-time Linux platform host; introduce measured timing/xrun gates, executable isolation and capability/resource budgets. Do not allow arbitrary plug-in native code in trusted audio.
5. Native app slices and App Maker integration, then migration batches driven by inventory and parity evidence.
6. Hardware and release gates.

## Quantitative acceptance targets (not measurements)

- 48 kHz / 128 samples: 2.667 ms audio callback deadline; measure worst-case, percentiles and xruns at sustained load; no callback allocation, locking or blocking I/O.
- 1920×1080 at 60 FPS landscape and 1080×1920 portrait: 16.67 ms frame deadline; actual target GPU, thermal and memory profiling required.
- Cartridge packages: exact version/schema, independent install, create-only export, bounded resources, failure isolation and preserved state.
- Regression rules accompany every implementation. Full CI on exact revision, plus actual device evidence for device claims.

Critical path: owner dependency review → native compositor and platform host → representative app parity → remaining migration and hardware soak. Hardware prototype availability may shift M3 and later windows materially. No credible percentage-complete or exact shipping date until inventory, measured velocity and board readiness are known.
