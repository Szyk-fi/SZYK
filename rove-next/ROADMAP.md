# ROVE Next — project timeline and acceptance gates

Updated 2026-12-14. This is a planning estimate, not a delivery commitment. The timeline assumes a small project team (primarily one owner plus agent-assisted development), sustained work, owner approval of dependency changes, access to a Mac and later a representative RK3588S2 board. PCB/enclosure production and funding schedules are separate dependencies, not yet estimated here. Ranges overlap only where work can genuinely proceed independently. Re-estimate after each acceptance gate; do not infer completion percentage from test count.

## Current verified baseline

Actions run 49309572457 passed on Linux and macOS at 6c543b8374a27fa8e562281aabcff22483051eae: live audio/CV/MIDI routing, Mixer monitoring, sample-backed cartridges, media catalog, and native Sampler Studio. CI includes native Swift type checks, not manual GUI/device acceptance. The sequencer foundation is a separate, pending-validation batch; live host integration requires reviewed dependency wiring.

Revision a2560d8065c6bdd4124a745d5b3128de92f70382, Actions run 49276138689: 146 Linux and 150 macOS tests passed, including strict Clippy and native SDK type checks. Eleven starter packages, five engine descriptors (including the bounded executable stereo interpreter). Next branch gpt/rove-next; legacy application unchanged. 152 legacy manifests inventoried; Mixer is a partial vertical slice, not full parity. Native Mac Cartridge Lab and Session/Mixer are development previews, not production Slint or embedded Linux. Owner confirmed the AppKit bundle opens on his Mac after repeated invisible-window failures (revision e867ef2; Actions run 49283106201 passed). This confirms startup only; audio, MIDI, full GUI acceptance, hot-unplug and hardware deadline tests remain unverified.

## This week's development backlog — December 14–20, 2026

Goal: a usable development build with installable, playable, independently testable cartridges. Stretch target, not a delivery commitment. Full production, hardware and legacy parity are separate acceptance gates.

| Task | Current status | Remaining acceptance gate |
|---|---|---|
| Cartridge graphics and animation | Implemented through UI 6, including embedded 16×16 RGB artwork | General image import/high-resolution assets; target graphics performance |
| Mobile shell | Scoped page/bank/touch/encoder model, remembered per-instance navigation, system snapshot, searchable launcher and persistent bottom navigation, bounded view metadata, both-orientation geometry tests, native Session/Mixer preview | Reviewed Slint dependency and actual mobile compositor, layout/device tests |
| Application lifecycle | Persistent host, focus-independent DSP, suspend/resume/close, direct PCM transport | Production device service, measured device scheduling and full routed-instance integration |
| Executable cartridges | Bounded stereo DSP interpreter, validated install, capability inspection, aggregate instruction admission, author/export/reopen and independent instances | Broader DSP ABI, device permissions, OS-level isolation, measured CPU/RAM and system-wide budgets |
| Recovery | Whole-host create-only checkpoints, rolling recovery, opt-in coalesced autosave, explicit restart/restore and preview request watchdog; exact package/code validation and stale-input protection | Production supervision, device fault injection, power-loss durability and live state/voice policy |
| Live routing | Fixed-node state-preserving topology exchange; prepared whole-stereo-graph replacement with bounded de-click and no allocator activity in tested path | Combined audio/CV live editing, retained processor state across node edits, event fencing, device integration |
| App Maker | Source/export/import, graphics, bounded DSP editing, isolated audition gate and tested immutable live-store deployment | Legacy App Maker integration and broader sandboxed authoring |
| Representative legacy slice | Mixer direct mix, faders, mute/solo, master controls and sampled strip peaks in native session panel | Legacy direct/FX-only/dry/both, modulation, track arm, shortcuts, presets and layout parity |
| End-to-end development gate | Actual CLI author/export/install/navigation/checkpoint/recovery/routed executable playback tested | Manual Mac acceptance, physical MIDI/audio, native app UX |
| GPU shader architecture | Bounded host-owned graphics scene; review proposal | Actual GPU backend and shader capability/runtime enforcement |
| Remaining legacy apps | 152-manifest inventory | Per-app migration and parity evidence |
| Target hardware/release | Separate | RK3588S2 audio, GPU, IO, board, battery/thermal, beta |

No fixed commercial launch date is part of this backlog. Owner dependency review, actual Mac testing and target hardware availability are explicit blockers. Update task status from measured evidence, not number of commits.

## Shared Mutable Instruments DSP direction

Replace the isolated Plaits-first port with a shared upstream DSP program. Preserve the existing ROVE Next architecture and quality gates. The 18-directory firmware inventory and first stmlib primitives are tracked in specs/mutable-dsp.md and migration/mutable-instruments-inventory.tsv. Continue the Foundry acceptance work in parallel with shared primitives; full native module integration requires the appropriate license, resource and dependency review.

## Expanded open-source instrument ecosystem

Track 30 additional DSP and instrument repositories in migration/open-dsp-inventory.tsv and specs/open-dsp-program.md. Prioritize audited permissive cores, reuse shared utilities, and distinguish native adapter approval, copyleft distribution review and circuit modelling. First non-Mutable slice is the MSFA DX7 bulk patch decoder; complete FM synthesis remains pending.

## Local audio intelligence and additional DSP sources

Use the owner-supplied Awesome Audio DSP catalog as a discovery index. Track the 20 candidates/references in migration/audio-intelligence-inventory.tsv and specs/audio-intelligence.md. Prioritize audio analysis, transcription, neural hardware modelling, speech cleanup and offline separation. Keep NPU experiments outside the callback. Review the existing Rust Plaits port before further duplicate migration. No model or dependency additions without review; resolve existing CI failures first.

## Next work in dependency order

1. Native startup confirmed by owner. Continue actual Mac lab acceptance for usability, sound, hot-unplug and latency; fix any issues. CI SDK type checking is not a GUI test.
2. Owner review of Slint and any additional sandbox/runtime dependencies. Do not circumvent protected manifests or quality policy.
3. Production Slint compositor and target layout tests. Bound graphics, separate UI from real-time audio, and preserve cartridge-defined pages and identity.
4. Real-time Linux platform host; preview render timing and an offline bounded PCM adapter probe are implemented, pending exact-revision CI. Introduce actual device timing/xrun gates, executable isolation and capability/resource budgets. Do not allow arbitrary plug-in native code in trusted audio.
5. Native app slices and App Maker integration, then migration batches driven by inventory and parity evidence.
6. Hardware and release gates.

## Quantitative acceptance targets (not measurements)

- 48 kHz / 128 samples: 2.667 ms audio callback deadline; measure worst-case, percentiles and xruns at sustained load; no callback allocation, locking or blocking I/O.
- 1920×1080 at 60 FPS landscape and 1080×1920 portrait: 16.67 ms frame deadline; actual target GPU, thermal and memory profiling required.
- Cartridge packages: exact version/schema, independent install, create-only export, bounded resources, failure isolation and preserved state.
- Regression rules accompany every implementation. Full CI on exact revision, plus actual device evidence for device claims.

Critical path: owner dependency review → native compositor and platform host → representative app parity → remaining migration and hardware soak. Hardware prototype availability may shift M3 and later windows materially. No credible percentage-complete or exact shipping date until inventory, measured velocity and board readiness are known.
