# LIQUID LIGHT V20–V25 integration

## What is implemented
- V20: synchronized file-based video (640×360 RGB at 60 fps), optional audio mux, and deterministic soundtrack envelope analysis in four bands. Audio/video inputs start at time zero. Video advances even during blackout. This is offline media synchronization, not direct live video/audio capture.
- V21: LLT1 60 timestamped command tape, recorded from the controlled helper plus opt-in CV socket. Live keyboard/mouse are disabled during recording; checkpoint loads are rejected. Replay follows 60 Hz presentation-relative command times; a live session with variable simulation backlog is not guaranteed to reproduce every prior liquid pixel. Start from known initial settings. Tape is not a full state/checkpoint or raw audio recording.
- V22: combined, A, B, dual A/B, and triple A/B/combined outputs in a single window or export atlas. Two underlying independent material states are retained; B continues simulating when displayed separately. Packed surfaces have local aspect and mask. The compositor must route tiles to actual separate outputs; no independent SDL windows or display synchronization implemented. The full-frame film finish is bypassed for packed layouts to avoid cross-tile bleed. Direct mouse interaction is disabled outside combined mode; use explicit plate selection and normalized controls.
- V23: local UDP CV adapter is disabled by default, listens only on 127.0.0.1 when enabled, and accepts only `cv <1..8> <-1..1>`. Channels: pressure, flow, tilt, drip gate, layer, rotation, film intensity, optics. Gate has hysteresis; pressure and gate state expire after 500 ms without updates. Continuous parameters other than pressure latch their latest values. Actual expansion-card ADC/transport/calibration remain outstanding. This adapter does not accept voltage values.
- V24: optional enhanced meniscus optics based on existing air phase gradients, directional refraction/glint, wetting and subpixel emulsion scattering. Optics at 0 preserves previous material optics. This is an optical approximation, not a new conserved emulsion-phase solver or calibrated liquid reference match. Surface and meniscus controls are appended to ROVE advanced rows (93 and 94).
- V25: quality-dependent halation samples (8/12/16 texture taps at performance/balanced/high) and avoids unnecessary pigment samples in material mode. Benchmark matrix covers three grid sizes and three layouts. No RK3588 benchmark or thermal result is claimed.

## Build and tests
From repository root:
```sh
cmake -S tools/liquid-light -B tools/liquid-light/build
cmake --build tools/liquid-light/build --parallel 4
c++ -std=c++17 -Wall -Wextra -pedantic tools/liquid-light/protocol_test.cpp -o /tmp/ll-protocol-test
/tmp/ll-protocol-test
python3 tools/liquid-light/smoke_test.py
python3 tools/liquid-light/validate_v25.py
python3 tools/liquid-light/benchmark.py liquid-bench --seconds 15
```
The standalone C++ protocol test passed locally against byte-identical copies of the three committed sources: CV validation, ordered tape replay, rejection of malformed input. The Python audio module passed an isolated FFmpeg test using a 60 Hz tone followed by silence, 60 frames, repeatable output and merged CV event. No SDL2 development headers or Rust toolchain in the test environment; native renderer, GLSL, UI and acceptance/benchmark suite remain unexecuted. Verify complete native build before using these features on stage.

## Export a soundtrack-driven clip
```sh
python3 tools/liquid-light/export_clip.py liquid-set \
  --video footage.mp4 --audio track.wav --audio-react \
  --bpm 124 --mod-amount 0.6 --preset 17 --optics 0.7 \
  --frames 300 --width 1920 --height 1080 --quality high
```
Use a new output directory. Maximum 1800 frames (30 seconds) per export. Supply `--surface dual --width 3840 --height 1080` for two 1920×1080 side-by-side tiles. `--loop-video` loops short video; audio is padded with silence. Source files, renderer, raw frames and generated modulation tape are hashed. Output is H.264/AAC; no lossless master yet. BPM is supplied by the user, not detected. To replay a recorded tape use `--tape take.llt`; omit `--audio-react` if it already contains audio packets.

## Live control tape
Launch the ROVE simulator with `ROVE_LIQUID_RECORD_TAPE=/absolute/path/new-take.llt` in its environment, then enter LIQUID LIGHT. Stop the projector normally to flush. A new recording path is required each launch. In a separate shell, for an explicitly enabled adapter (`ROVE_LIQUID_CV_PORT=19001` set in simulator environment):
```sh
python3 -c 'import socket; s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); s.sendto(b"cv 1 0.7",("127.0.0.1",19001))'
```
Hardware driver should periodically refresh pressure/gate state and handle calibration before sending normalized values. The control socket is intentionally local and unauthenticated; enable only in a trusted local environment.

## Release gates
Native C++/GLSL compile and runtime, Rust/Slint build, same-host export repeatability, loopback CV timing, actual expansion card integration, physical display routing, full live capture, reference-based optical tuning, RK3588 graphics driver support, sustained 1080p60 thermal/performance validation and long-running stability. Not a release candidate.
