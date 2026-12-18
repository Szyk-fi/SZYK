# ROVE Next device layer

`rove-device` runs the persistent host on a real audio device, takes MIDI in, and draws the Slint shell. It is the first end-to-end slice of the device OS: the same binary is meant to run on a Mac now and on the RK3588S2 board (ALSA, Slint's linuxkms backend) later.

## Run it

```sh
cd rove-next/device
cargo run --release
```

It opens the default output at 48 kHz, installs the bundled cartridges from `rove-next/cartridges/` into a per-user store on first start, and opens ROVE Analog (the Plaits virtual-analog engine) focused.

- Pads: the 4x4 grid on the right, lowest note bottom-left, Oct -/+ above.
- Computer keyboard: `A W S E D F T G Y H U J K` play an octave, `Z`/`X` change octave.
- MIDI: every input present at start plays the focused app (note on/off, all-notes-off).
- Encoders: drag a control tile up or right to raise it. The eight tiles are the hardware encoder bank.
- Corner menu (ROVE, top left): Home (installed apps), the open app, Mixer (level, mute, solo, close), Settings, All notes off.

Options: `--app ID[:RELEASE]` or `--app none`, `--store DIR` (or `ROVE_DEVICE_STORE`), `--no-audio` (a timed stand-in instead of a sound card), `--headless --seconds N` (no window: plays middle C briefly and prints the timing counters; for board bring-up).

## How it is built

Three threads, one owner each:

| Thread | Owns | Never does |
| --- | --- | --- |
| Render worker | `Host`, `Shell`, registry, store | touch the device |
| Device callback | the read end of a lock-free ring | lock, allocate, log, call the host |
| UI | the Slint window | touch audio state directly |

The worker renders 128-frame blocks ahead into an `rtrb` ring of 4 blocks (10.7 ms) and applies commands between blocks, so slow control work (launching, an engine re-prepare) can't glitch the callback unless it takes longer than the buffered audio. The status line shows device underruns, renders slower than the 2.667 ms block period, and the worst render time.

This folder is its own Cargo workspace. The core workspace in `crates/` keeps its reviewed dependency allow-list (`harness/boundaries.py`) and does not depend on anything here. `tools/local_ci.py` runs this workspace's fmt, tests and clippy after the core gate.

## Not done yet

- Real-time thread priority and measured latency on the board; the ring depth is a development default.
- Linux board specifics: linuxkms/DRM backend, touch input, the physical pads, encoders and buttons over the MCU link.
- MIDI hot-plug, MIDI out, audio input, outputs beyond the first stereo pair.
- Pad velocity and aftertouch (touch pads send a fixed velocity of 100).
- The other nine launch apps, sessions and saving.
