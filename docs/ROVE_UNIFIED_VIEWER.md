# Unified viewer integration — 2026-12-10

Source: migration 0fed24edb30b18f1543aa03a61398be241aef80b, previous main b2cf273544133bd5489424576273d7f0ce18a997. Preserve V34 material shaders and app control defaults. Use the migration branch's native panel, shared UI and GPU lab, MILK and Prism 3D implementations, and current main's PSYCHE (identical app blobs to the latest pinned audio branch at integration). Both master audio taps retained. Fix reported missing decimal zeroes and subtraction whitespace. New no-argument interactive launch selects Pixel-perfect. Existing explicit view and render modes remain.

## Mac

From the unified checkout, install CMake, SDL2 and ffmpeg if missing, then:

```sh
cmake -S tools/liquid-light -B tools/liquid-light/build -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$(brew --prefix sdl2)"
cmake --build tools/liquid-light/build --parallel 4
bash tools/milk/build-helper.sh
cargo check --release --example slint_home_live
cargo run --release --example slint_home_live -- --view pixel-perfect
```

Set ROVE_MILK_PRESETS to your existing local preset library if needed. No preset pack is copied or downloaded implicitly by the viewer. Use --view pixel-perfect --software to diagnose GPU initialization. Use --rk3588-list to print built-in manifests; --render-1080p with an empty output directory and tools/check_rove_1080p.py for full catalog coverage. See docs/ROVE_NATIVE_1080P.md.

## Limits

145 tracked manifest files including LIQUID LIGHT, MILK, Prism 3D, PSYCHE. The latter remains a bundled browser companion; not an embedded Slint visual renderer. No native DJ app source/manifest was present on these branches. No native Rust/Slint build, helper compilation, GPU playback or per-app layout audit executed in this session. Existing local changes not overwritten. Report native errors before claiming full verification.
