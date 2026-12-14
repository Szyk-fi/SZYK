# Cartridge contract regression gate

New rules enforced by the existing full quality harness, through the automatically discovered Cargo integration test `cartridge_contract_gate`. No protected runner, dependency, suppression or baseline change is necessary.

- Discover all direct .roveapp files in cartridges/ and .rovesrc files in app-maker/examples/ rather than only testing a manually curated subset.
- Require regular files, nonempty catalogs and filename/identity agreement for shipped examples. Installed user files have their existing versioned naming rule; this rule applies only to repository examples.
- Require all ten starter releases to remain covered unless a future reviewed migration replaces them.
- Every cartridge must decode using the actual installer, round-trip canonically, retain immutable factory settings despite independent instance changes, and pass the independent DSP audition gate for factory settings and all declared actions.
- Reject unsupported native execution, incompatible host versions and unexpected trailing content for each package.
- Every author source must compile deterministically and pass the same audition gate without installing into a store.
- New visuals must use validated theme/widget tokens; unknown/duplicate tokens and unsupported UI versions are rejected by cartridge_visuals tests. Source reopening and visual protocol tests run in the macOS matrix.

Run `python3 harness/check.py full` from rove-next. The existing runner remains authoritative and still enforces formatting, source ratchets, dependency boundaries, strict Clippy and all tests. These are functional contract rules, not a proof of hostile native-code isolation, raw DSP safety or hardware performance. When the graphics contract grows, add new rejection/round-trip rules before treating the feature as complete.

UI 3 artwork regression tests enforce ordered canonical serialization, strict integer geometry and color, same-cartridge control binding, the 32-shape cap and fail-closed version handling. The macOS authoring tests also enforce source reopening, protocol validation and normalized bar geometry. Graphic Poly must remain in the discovered example suite.

UI 4 tests enforce bounded FFT indices, recognized protected audio telemetry sources, version gating, finite/clamped renderer values, missing-telemetry silence, and source round-trip. Reactive Poly is included in the discovery suite. Actual graphics timing remains a target-device gate.

UI 5 adds period bounds, minimum/maximum phase geometry, no animation in older formats, and mixed reactive/animated source round-trip. Pulse Poly is a required discovered example.

Executable program cartridges add fixed instruction/register/state bounds, allocator-instrumented processing, independent state, exact program-source provenance in presets and arrangements, and actual routed audio output. The discovery gate now covers ten starter releases and their supported executable modes; native code remains forbidden.
