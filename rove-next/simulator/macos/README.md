# ROVE OS native cartridge lab (macOS)

From the rove-next workspace run:

```sh
bash simulator/macos/run.sh
```

Requires Rust stable and Xcode command line tools with macOS SDK. The script builds the trusted Rust runtime in a separate build directory, installs starter packages in ~/Library/Application Support/ROVE Next Preview/cartridges, compiles a native SwiftUI test window and launches it. The original ROVE installation is not touched. Select an installed cartridge, adjust normalized controls, choose a MIDI note and audition. Effects receive a short deterministic tone burst; instruments receive a note for 500 ms; ADSR receives a gate for 500 ms and displays real CV without audible sound. Each preview is a new two-second offline DSP render. The waveform shows 250 min/max bins; audio plays through the OS default output via AVAudioPlayer. Temporary WAV is removed after data is read. INSTALL opens the native file chooser for data-only .roveapp packages. No code from cartridges is executed.

This is a functional native **test utility**, not the production Slint compositor or real-time audio service. Controls apply on the next audition; no held-note performance, streaming input, persistent per-instance control edits, physical MIDI, background audio, custom app UI, code sandbox, target performance or exact display pixel mapping is implemented. Resize for portrait/landscape layout. System frameworks avoid changes to the current Cargo dependency approval policy. Production Slint/CPAL integration needs a separately reviewed dependency and architecture update. No device or listening test can be inferred from CI compilation.

A Rust integration test checks the actual CLI and WAV; on macOS a separate test type-checks the native source using the installed SDK.

## Live preview mode

LIVE starts a persistent Rust subprocess and AVAudioEngine player. Eight latching pads send held-note snapshots (tap again to release); RELEASE ALL releases all held notes, STOP tears down the stream. Effects receive a gently gated test tone, ADSR receives a binary gate, synth receives polyphonic note events. Controls are applied to the prepared instance on the next pull; prepare-only changes rebuild effect state. The original AUDITION mode remains available. Stream requests and reads occur on a serial worker, not inside a render callback. Audio is scheduled in 1024-frame packets at 48 kHz, with at most three queued and one in flight. UI waveform and meters reflect generated, not necessarily already played, samples. This is a buffered simulator transport, not a measured low-latency service; underflow, actual device latency, physical MIDI and production Slint remain unverified. No new Rust dependency or quality policy change.

## Performance inputs

Select one CoreMIDI input from the device picker, then press LIVE. The source list refreshes once per second; a missing source disconnects and clears MIDI-owned notes. MIDI 1.0 UMP note on/off, velocity-zero note off, CC120 and CC123 are supported. Group/channel ownership is retained in the input layer and merged into one preview channel using maximum velocity per pitch; no MPE, sustain pedal, pitch bend or CC mapping yet. Physical MIDI input is inactive when not live. The computer keyboard uses physical ANSI key positions A W S E D F T G Y H U J K for a chromatic octave from the chosen MIDI base note. Key repeats do not add notes, and key release follows the original pitch even after the base note changes. Keyboard notes clear when focus is lost; RELEASE ALL, STOP and app switch clear all owners. Pads remain latching. CoreMIDI callback messages are generation-checked after source switching. Live transport accepts key:velocity snapshots; a note pressed and released entirely between pulls may be missed, and velocity changes at an already held pitch retrigger rather than implement aftertouch. Device, hot-unplug and end-to-end timing still need manual tests. macOS CI type-checks CoreMIDI and runs independent Swift ownership/parser tests; Rust tests check velocity-dependent output.
