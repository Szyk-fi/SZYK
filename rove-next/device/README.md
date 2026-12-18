# ROVE Next device layer

`rove-device` runs the persistent host on a real audio device, takes MIDI in, and draws the Slint shell. It is the first end-to-end slice of the device OS: the same binary is meant to run on a Mac now and on the RK3588S2 board (ALSA, Slint's linuxkms backend) later.

## Run it

```sh
cd rove-next/device
cargo run --release
```

It opens the default output at 48 kHz, installs the bundled cartridges from `rove-next/cartridges/` into a per-user store on first start, and opens the Rack with two slots: ROVE Analog (the Plaits virtual-analog engine), selected, and ROVE FM Keys.

## The Rack

The Rack is the home screen and the mixer. It holds up to 8 slots. Each slot is one sound source followed by up to 2 effects in series:

- Tap a slot's name to open the full app; `‹ Rack` goes back.
- Tap the round dot to select a slot without opening it. Pads, the keyboard and MIDI play the selected slot.
- `Link` layers a slot: linked slots play along with the selected one.
- The four knobs are the slot's macros: the first four controls of the app's first page.
- `+ FX` adds an effect (delay, reverb, granular...) after the source; tap an effect to open it, `×` to take it out.
- `Engine` swaps the source for another sound and keeps the slot's effects, level, mute and link.
- Level and Mute act on the end of the chain. Master is at the bottom.

- Pads: the device has hardware pads, so the screen has none. Oct -/+ sits on the app screen.
- Computer keyboard: `A W S E D F T G Y H U J K` play an octave, `Z`/`X` change octave.
- MIDI: every input present at start plays the selected and linked slots (note on/off, all-notes-off).
- Encoders: drag a control tile up or right to raise it. The eight tiles are the hardware encoder bank.
- Corner menu (ROVE, top left): Rack, the open app, Settings, All notes off.

Options: `--app ID[:RELEASE],ID...` (the starting slots) or `--app none`, `--store DIR` (or `ROVE_DEVICE_STORE`), `--no-audio` (a timed stand-in instead of a sound card), `--headless --seconds N` (no window: plays middle C briefly and prints the timing counters; for board bring-up).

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
- The other launch apps (Sampler, Drums, Sequencer, Busker, DJ, Patch, Liquid Light), a master effects slot, saving the Rack.
