# Existing Mutable Instruments apps — RK3588S2 simulator batch

Only the 24 apps already present in `docs/MI_MODULES.md` and the manifests are eligible. No VCV Rack, Branches, Edges, Grids, Volts or new DSP. The existing Plaits-specific example remains unchanged.

## Run
```sh
cargo run --release --example rove_mi_rk3588 -- --list
cargo run --release --example rove_mi_rk3588 -- rings
cargo run --release --example rove_mi_rk3588 -- beads --panel-only
cargo test --release --example rove_mi_rk3588 -- --test-threads=1
```

Digital (15): Plaits, Beads, Braids, Clouds, Elements, Frames, Marbles, Peaks, Rings, Stages, Streams, Tides, Tides 1, Warps, Yarns. Existing analog circuit models (9): Veils, Blinds, Shades, Kinks, Links, Ripples, Shelves, Blades, Ears.

Exactly one manifest is instantiated per process via the existing Registry, standard AppContext and LazyApp. All names, parameter values and edits come from the real module controller interface. CPAL selects the native output backend. Transport and pad-mode buttons use the existing capability methods. Registry-provided test tone (where present) can be explicitly patched to port 0; it is not automatically routed and is not a guarantee of audible output. Other ports and output monitoring must be configured through the existing module controls where available. CV-only and MIDI-only modules need suitable receiving hardware/apps for complete end-to-end testing; no pretend audio output is synthesized for them. The 260 x 100 mm front profile and 16 20 mm pads reuse the Plaits preview geometry, with one simulated right-hand sensor.

This is a common functional migration shell, NOT a completed native 1080p redesign of each app. Existing wide/slide rendering, app-specific gestures, presets, external MIDI, real input capture, CV routing between multiple modules, all secondary patch ports and hardware integration still need separate work. The native code has not been compiled or run on macOS or Linux ARM64. Tests are added but not executed. Main is untouched. Keep the existing simulator for full workflows in the meantime.
