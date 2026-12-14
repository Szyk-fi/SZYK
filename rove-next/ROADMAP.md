# ROVE Next — project timeline and acceptance gates

Updated 2026-12-14. This is a planning estimate, not a delivery commitment. The timeline assumes a small project team (primarily one owner plus agent-assisted development), sustained work, owner approval of dependency changes, access to a Mac and later a representative RK3588S2 board. PCB/enclosure production and funding schedules are separate dependencies, not yet estimated here. Ranges overlap only where work can genuinely proceed independently. Re-estimate after each acceptance gate; do not infer completion percentage from test count.

## Current baseline

Last fully verified revision: 03086c577106ca24222a91feb57b7bcd96fe00b8, Actions run 49266089329, 128 Linux / 132 macOS tests passed. UI 5 passed 129 Linux / 133 macOS tests (7ec73857af4c4c01a2909ab8523af150cd527501; run 49267990602). Current work adds persistent host, checkpoint recovery, routing de-click, bounded executable DSP and migration inventory. Full validation of the current increment is required. Four trusted DSP engines; nine starter packages with UI 5. Next branch gpt/rove-next; legacy application unchanged. Native Mac Cartridge Lab is a development preview, not production Slint or embedded Linux. 152 legacy manifests inventoried; Mixer initial slice only, no full migration parity demonstrated.

## This week's development backlog — December 14–20, 2026

Goal: a usable development build with installable, playable, independently testable cartridges. Stretch target, not a promise. No claim that full production, hardware or legacy parity can be completed in a week.

| Priority | Task | Exit gate |
|---|---|---|
| P0 | Current preview acceptance | Run Mac lab; audio, MIDI, preset/arrangement, author/export/import and both orientations work |
| P0 | Native mobile shell | Owner-reviewed Slint dependency; launcher, bottom page strip, touch/encoder event contract and layout tests |
| P0 | Application lifecycle | Stable instance identities, independent state, suspend/resume/close, bounded service requests, recovery |
| P0 | Executable cartridge architecture | Define capability-scoped ABI, fault/resource limits and independent execution; no untrusted native code in trusted audio |
| P1 | Graphics | UI 5 bounded animation; custom image assets and reviewed GPU strategy |
| P1 | Live routing | Validated topology exchange, preserve state, bounded ownership handoff, de-clicking and node lifecycle |
| P1 | Authoring | Integrate App Maker export/import and isolated testing; preserve sources and validated graphics |
| P1 | Representative legacy slice | Start with Mixer/Plaits or another small dependency slice; demonstrate parity, no silent feature loss |
| P2 | Remaining apps | Inventory and migrate in batches with per-app parity evidence |
| Separate | Target hardware and release | Linux audio/MIDI, GPU profiling, board bring-up, battery/thermal, beta, production readiness |

No fixed commercial launch date is part of this backlog. Owner dependency review, actual Mac testing and target hardware availability are explicit blockers. Update task status from measured evidence, not number of commits.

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
