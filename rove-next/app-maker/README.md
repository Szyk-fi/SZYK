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

## Native authoring studio

The Mac Cartridge Lab home screen now includes APP MAKER / NEW CARTRIDGE. Choose a trusted engine, identity, release and icon; assign controls to titled pages, set normalized defaults, and create set/add/scale actions. The bottom page selector moves between identity, controls, actions and review. CHECK tests the draft without installation. AUDITION renders a fresh two-second factory-state fixture with real audio or CV visualization. EXPORT runs the complete test gate again and saves a create-only .roveapp file. SAVE SOURCE COPY writes a .rovesrc file for CLI editing/reuse; OPEN SOURCE reopens a validated copy and confirms replacement of the current draft. V1 sources without custom pages are opened with a generated Main page. The default folders are ~/Library/Application Support/ROVE Next Preview/app-maker/{sources,exports}. Export is separate from the installed cartridge store; explicit INSTALL is required. This is a new bounded authoring panel in the Next lab, not a migration or modification of the legacy App Maker project. No arbitrary DSP or new dependencies. Native dialogs and playback still need manual verification.

UI 2 visual options: five accent palettes and per-control sliders or rotary knobs. The editor previews the same host-owned widgets and saves their definitions in the source/export. Amber Envelope is an independently installable example. Reopening retains page/control order, actions, normalized overrides and visual declarations; omitted defaults are expanded from the current engine schema. Original files are not overwritten. No custom images, vector assets, or GPU shaders are executable in this version.

UI 3 adds bounded vector artwork. Open ARTWORK to insert/edit up to 32 ordered shapes in a 1000-unit square and preview them with current draft controls. A bar can read a normalized control value. Graphic Poly is the shipped example, including an independently editable source. Source save, reopen, check and export retain the scene. The native tester fits the square uniformly above the audio analysis panel; custom graphics cannot intercept the controls. See specs/cartridge-art.md. Arbitrary SVG, bitmaps, shader programs and device GPU acceleration remain outside the current contract.

## Tested deployment into an existing session

Export remains separate from installation. `author deploy STORE PACKAGE.roveapp` reads the candidate once, runs the existing fresh-processor smoke and action tests, then publishes those same validated package contents using the immutable release store. Duplicate releases are rejected; use a new release number for an update. `preview catalog-all STORE` returns every release rather than only the newest. In the native live session, Home / TEST & INSTALL runs deployment in a separate worker process against the current session's store; Refresh Library discovers external installs. Existing running instances are not replaced, and launch remains explicit. The isolated launcher selects its own store; deployment does not copy files into the normal lab. Tests cover export, deployment, duplicate rejection, discovery and retaining old instance state with a live host. This is process-separated trusted testing, not an OS security sandbox; CPU contention and actual audio continuity still require device tests.
