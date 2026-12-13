# ROVE Next architecture and migration contract

## Boundaries
- core: typed parameter metadata, identities and validation, no platform dependencies.
- SDK: processor contract and typed capabilities; depends only on core.
- audio: owns preallocated buffers and executes DSP; depends on SDK/core. No filesystem, GUI, network or blocking synchronization on callback paths.
- runtime: non-real-time lifecycle, instance creation, state, graph compilation and worker supervision.
- future graph: compile routing off-thread, validate cycles explicitly, publish bounded execution plans; feedback requires explicit delay.
- future render: GPU textures and compositor; Slint presentation separated from audio. Benchmark Vulkan/DRM/KMS on target before locking backend.
- future platform: Linux ALSA, MIDI, hardware IO and macOS simulator adapters.
- future storage: versioned state, instance namespaces, atomic writes, migration and recovery.
- future sandbox: untrusted applications in isolated processes, capabilities, resource limits and validated packages; never grant arbitrary native code access to the trusted audio process.

## Invariants
One stable parameter ID defines units, range, default, scaling and smoothing. UI, automation, modulation and persistence derive from that metadata. Readouts and actions are separate from parameters. Audio/MIDI/CV ports are explicit, not inferred from names. Every instance owns state, ports and persistence. No silent loss of unsupported legacy features.

## Migration gates
1. Freeze a reference inventory of manifests, assets, controls, presets, tests and observed behavior.
2. Establish core and SDK contracts and harness. Install upstream agent-quality-harness skill using its documented installer; local checks do not substitute for the skill.
3. Build single-thread preallocated audio execution first, then benchmark graph scheduling. Never assume more threads improve deadline reliability.
4. Implement platform adapters, persistence, rendering and UI.
5. Port representative apps: Mixer, Plaits, Sampler, Foundry, Super Synth, DJ, Liquid Light.
6. Compare outputs, controls, saved state and measured timings against reference. Migrate remaining apps in batches.
7. App Maker publishes only validated packages from isolated builds.
8. Hardware validation and release cutover.

## Acceptance
At 48 kHz / 128 frames the deadline is 2.667 ms. Measure worst-case and percentile callback timings, xruns, allocations, locks, memory, GPU frame time, thermal behavior and sustained multi-app workloads on real hardware. No claims of performance gains until measured. Preserve existing tests and require equivalent or stronger migration evidence. No weakening policy to make a build pass.
