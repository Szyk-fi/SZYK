# ROVE App Maker export interface

The existing App Maker can now generate a renderer-independent source document without changing ROVE OS code. The source format is ROVE-AUTHOR 1: ordered id/release/title/icon/engine header, zero or more normalized default overrides, and optional ui marker followed by the ROVE-UI 1 program. See examples/pulse_envelope.rovesrc.

From the rove-next workspace:

```sh
cargo run --locked -p rove-runtime -- author catalog
cargo run --locked -p rove-runtime -- author check app-maker/examples/pulse_envelope.rovesrc
mkdir -p cartridge-exports
cargo run --locked -p rove-runtime -- author export app-maker/examples/pulse_envelope.rovesrc cartridge-exports/pulse_envelope.roveapp
cargo run --locked -p rove-runtime -- author test cartridge-exports/pulse_envelope.roveapp
```

The check/export gate instantiates fresh processors in memory, renders a deterministic two-second fixture at 48 kHz, and repeats independently for every declared action from factory settings. No live store, audio device or main application is accessed. Output length, finite protected amplitude and CV silence are validated; silence is allowed because a valid patch may intentionally mute its output. This is a functional smoke gate, not sound quality, raw DSP safety or real-time performance certification. Export is create-only, then the user may explicitly import the file into a chosen test store using existing cartridge install. It does not update the existing App Maker GUI or install the result.

The author catalog returns engine/control schema and normalized defaults. Source cannot introduce native code, arbitrary DSP, custom shaders or scripts; it can configure existing trusted engines and define V2 pages/actions. Package and source limits remain 64 KiB. No new dependencies or protected policy changes.
