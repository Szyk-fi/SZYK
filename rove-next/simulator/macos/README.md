# ROVE OS native cartridge lab (macOS)

From the rove-next workspace run:

```sh
bash simulator/macos/run.sh
```

Requires Rust stable and Xcode command line tools with macOS SDK. The script builds the trusted Rust runtime in a separate build directory, installs starter packages in ~/Library/Application Support/ROVE Next Preview/cartridges, compiles a native SwiftUI test window and launches it. The original ROVE installation is not touched. Select an installed cartridge, adjust normalized controls, choose a MIDI note and audition. Effects receive a short deterministic tone burst; instruments receive a note for 500 ms; ADSR receives a gate for 500 ms and displays real CV without audible sound. Each preview is a new two-second offline DSP render. The waveform shows 250 min/max bins; audio plays through the OS default output via AVAudioPlayer. Temporary WAV is removed after data is read. INSTALL opens the native file chooser for data-only .roveapp packages. No code from cartridges is executed.

This is a functional native **test utility**, not the production Slint compositor or real-time audio service. Controls apply on the next audition; no held-note performance, streaming input, persistent per-instance control edits, physical MIDI, background audio, custom app UI, code sandbox, target performance or exact display pixel mapping is implemented. Resize for portrait/landscape layout. System frameworks avoid changes to the current Cargo dependency approval policy. Production Slint/CPAL integration needs a separately reviewed dependency and architecture update. No device or listening test can be inferred from CI compilation.

A Rust integration test checks the actual CLI and WAV; on macOS a separate test type-checks the native source using the installed SDK.
