# ROVE arrangements V1

A user-owned .rovearr file wraps the versioned project codec with exact installed package references. Independent of package installation, it stores stable instance IDs, parameters, audio and typed CV edges, modulation depths and output. Restore validates all package references, engine schema identity and the combined graph compiler. A missing release is an error, not a silent upgrade. Maximum 16 preview modules and 1 MiB per file. Save publishes a new file without overwriting existing paths; no full power-loss durability guarantee.

CLI from the workspace (use the same isolated store as the Mac preview):
```sh
cargo run --locked -p rove-runtime -- arrangement build "$STORE" example.rovearr \
  add:reference_poly:1 add:adsr:1 add:stereo_delay:1 \
  set:0:gain:0 mod:1:envelope:0:gain:1 audio:0:2:0 out:2
cargo run --locked -p rove-runtime -- arrangement edit "$STORE" example.rovearr revised.rovearr \
  add:stereo_reverb:1 audio:2:3:0 out:3 set:2:mix:0.25
cargo run --locked -p rove-runtime -- arrangement describe "$STORE" revised.rovearr
```

Add assigns monotonically increasing IDs, remove clears incident connections. Other operations: remove:ID, out:ID, set:ID:CONTROL:NORMALIZED, audio:FROM:TO:DELAYFLAG, cv:FROM:OUTPUT:TO:INPUT:DELAYFLAG, mod:FROM:OUTPUT:TO:CONTROL:DEPTH. un-audio/un-cv/un-mod take the same fields as the corresponding connection. Delay flag is 0 or 1. Edit operations are offline, then the whole candidate is validated and published. No source file mutation on failure. Native preview loads a selected .rovearr and can save the current settings under a new filename; graphical routing editor remains pending. Live controls only during playback; prepare-only controls are editable offline. All instruments receive the same held notes and unpatched named gate inputs receive the combined gate. Snapshot event count cannot exceed the existing graph maximum (256). First envelope output is monitored in the CV lane. No independent MIDI destinations, live topology swap, device latency evidence, external audio input or arbitrary executable packages yet.
