# Original ROVE apps in the browser

The browser runs the actual Rust App implementations and their Rust/C++ DSP.
`sync_sources.py` copies the selected modules from the native repository and
records SHA-256 provenance. It applies only these documented platform changes:

- Replace desktop window polling with browser input; serialize native UI DTOs.
- Map the native filesystem root to `/rove` in a WASI in-memory filesystem.
- Run background file/inference jobs cooperatively in the dedicated worker.
- Keep the shared AudioBus, NoteBus, ModBus, clock, presets, app controls and DSP.
- Add file-change notifications that call the apps' existing scanners/loaders.
- Replace Outcrop's desktop dynamic loader/thread with isolated firmware Wasm images
  and Asyncify. The three original firmware implementations and their ISR code
  are unchanged; `build_oc.py` contains the host adaptation and source lists.

Burrow retains the unmodified Lua 5.3 scripts/prelude/musicutil in Fengari's Lua
5.3 VM, its touch/grid/arc presentation, and now uses the **original Rust**
`norns/engine.rs` for PolyPerc/softcut and the native NoteBus for outgoing MIDI.
It is not a native `mlua` build or the SuperCollider norns firmware.

The main engine lives in a dedicated Worker. A three-block, 512-frame PCM queue
feeds an AudioWorklet, keeping drawing, file decoding and inference out of the
audio callback. Native DSP runs at 48 kHz in 128-frame blocks. The original
per-app and final tanh limiting replaces the old browser compressor. UI messages
and the browser audio queue add latency compared with the device.

## Build

Requires Rust 1.98.1 with `rustup target add wasm32-wasip1`, official WASI SDK 34
and Binaryen 133 (`wasm-opt`). In a corresponding-source archive, the archive
root provides `vendor/` and the original native `build.rs` needed by the build.
In the full repository, use that repository as `ROVE_NATIVE_REPO` instead.

```sh
export ROVE_NATIVE_REPO=/path/to/native-repository-or-source-archive
export WASI_SDK_PATH=/path/to/wasi-sdk-34.0-arm64-macos
export WASM_OPT=/path/to/binaryen-version_133/bin/wasm-opt
# In the full native repository, refresh/verify the source snapshot first:
# python3 native/sync_sources.py "$ROVE_NATIVE_REPO" --verify
cargo build --manifest-path native/Cargo.toml --release --target wasm32-wasip1
python3 native/build_oc.py
cp native/target/wasm32-wasip1/release/rove_browser_native.wasm assets/native/rove.wasm
```

Update `assets/native/meta.json` with the new Wasm SHA-256, and run
`python3 tools/wire_apps.py` to refresh the entry-point URLs. Rebuild the
corresponding-source archive with `native/package_source.py` before publishing.
The native source/runtime version, factory asset manifest and provenance are
included with the published source. Native source and QA tools are excluded
from the public site itself; its source archive is downloadable separately.

## Tests

`node tools/qa/native-test.mjs` runs the compiled Wasm in WASI, including actual
sampler playback/recording, audio capture from Voltage, Burrow MIDI into Voltage,
Turing CV into Voltage, original app rendering/processing, and Outcrop OLED frames.
`tools/qa/native-browser.html` checks the actual browser worker/audio graph,
touch adapters, libraries, audio and Burrow. The older JavaScript-adaptation
harness describes the superseded implementation and is not the acceptance test.

## Browser boundaries

Physical RF reception, external MIDI/CV/USB devices, serialosc and SD-card access
are not implemented by the browser host. The Radio app can play local files;
the built-in radio/field recorder/high-fidelity player are device product
features. Microphone/line capture is available only after the user's explicit
browser permission. Browser storage has quota limits; download backups for
important recordings. Native app limits, including Chop's 128 pads/eight banks,
remain the native limits. This build is not bit-for-bit certified against
hardware audio or every firmware operation.

## Source and licences

ROVE-owned source keeps its original MIT licence. Mutable Instruments' DSP,
Fjord's MSFA engine, Outcrop-family firmware and the other bundled components retain
their own notices/licences. The downloadable corresponding-source archive
contains the selected vendor sources, notices, the browser adaptations and build
instructions; distributing the Wasm does not relicense these components as MIT.
