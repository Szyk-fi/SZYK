# Soundpipe timing, segments and signal math (candidate batch)

Upstream: [PaulBatchelor/Soundpipe](https://github.com/PaulBatchelor/Soundpipe/tree/3efb43bdabd0ed23b17c694292b5a79f1692a3ea).
Exact revision: `3efb43bdabd0ed23b17c694292b5a79f1692a3ea`. Root MIT notice (Paul Batchelor 2020) inspected; the existing `soundpipe.rs` retains it. No third-party native binaries, build scripts, dependencies, assets, or project branding have been imported. The selected files have no additional embedded attribution in their text; this is preliminary evidence, not redistribution clearance. Other Soundpipe modules with inherited Csound or Protrekkr code were deliberately excluded pending separate file-level review.

| Selected file | Git blob SHA-1 |
|---|---|
| `LICENSE` | `15064810a4fac004810f579adf27579bfccc0a89` |
| `modules/dmetro.c` | `b3d2abff8b0ad40f5a87fe70314e183b2a97afa8` |
| `modules/clock.c` | `7c9c70283b60fd0ac76c608ad790672912302006` |
| `modules/dtrig.c` | `24218499f64489538e59654af4b4431e24abbc54` |
| `modules/timer.c` | `e06ebb1a0ac6ddd64df5f8887f03b31a1f004618` |
| `modules/phasor.c` | `1eb091fa82f13805665407c337e804d3af21b1d9` |
| `modules/line.c` | `b2f78264ba31fa69be83f4506a468a53af5f5786` |
| `modules/tenv2.c` | `6bdf2fbb655e852b529ef4d2ca639493a29c74db` |
| `modules/tseg.c` | `b13050f65a2c9faf9db42be62f850b44e2b8ce83` |
| `modules/scale.c` | `06b6b36fd47a1d1550896136ba6c8d1a96b73e7d` |
| `modules/biscale.c` | `ff801dcc65f643d509b685cbf0395a2889212242` |
| `modules/clamp.c` | `ef1eefb94f1968e01482eeacba367507d5268aed` |
| `modules/crossfade.c` | `8043eef7a3b80ea93ad96d89d329873903e83405` |

The GitHub connector retrieved these blobs at the pinned revision; every Git blob hash was independently recomputed from its exact bytes. The local external evidence repository is a **selected-file snapshot**, not the original upstream Git checkout. `dsp_intake.py` inventoried 13 source/license files, all unreviewed. `dsp_audit.py` could not run ScanCode because the scanner is unavailable on this executor; no license scan clearance is asserted.

## Shared DSP capability contract

| Kernel | Inputs/outputs | Timing and intentional adaptations |
|---|---|---|
| IntervalClock | nonzero sample period, bool reset -> bool pulse | Immediate first pulse; floor(seconds * sample rate) + 1 in seconds/tempo helper as upstream. Period change takes effect at next pulse. |
| TriggerTimer | bool start/stop pulse -> held elapsed u64 samples | Alternating start/stop; saturating counter instead of source integer limit; duration in samples, not source seconds. |
| TriggerPattern | caller-owned nonempty table of positive intervals, initial delay, looping, bool restart -> bool pulse | Sample-count intervals instead of floating seconds and scale; no table allocation. Finite non-loop sequence stops after final pulse. |
| Phasor | 8–192 kHz, signed frequency in ±sample rate, initial normalized phase -> f64 phase | Before-increment output; exact phase reset, bounded wrap, explicitly non-bandlimited. |
| TriggeredLine | finite start/end, u32 duration, bool retrigger -> f32 | Silent before trigger, start on trigger, exact target after N further samples; zero duration jumps. Config resets. |
| ToggleEnvelope | attack/release samples, bool toggle -> normalized f32 | Interrupted ramps take the full configured duration from the current level instead of source fixed full-scale slope. Zero duration immediate. |
| CurvedSegment | borrowed prepared exponential curve, finite initial/target, sample duration -> f32 | Uses existing sndkit ExponentialMap table; Nth sample exact endpoint; 0/1 sample duration immediate; no callback coefficient preparation. |
| SignalRange | finite endpoints, normalized unipolar or bipolar input -> f32 | Inverted mapping supported; rejects out-of-domain coordinates; uses f64 intermediates. |
| clamp_signal | finite signal and ordered finite bounds -> f32 | Invalid bounds rejected explicitly. |
| crossfade | finite input pair and 0–1 position -> f32 | Linear blend; double precision intermediates. |

All APIs are independent per-instance state (or pure functions), have constant bounded sample operations, do not allocate, lock or require a platform service. Calls marked trigger expect a discrete boolean pulse; edge detection belongs to the caller. No cartridge, controller, audio plugin or runtime registration is claimed. Inline and borrowed storage only. Existing SDK behavior and protected policy remain unchanged.

## Evidence and qualification

- Ten inventory entries remain `unqualified`. No source-size or suppression waiver.
- Added nine Rust unit tests covering periods, forced reset, elapsed hold, delayed loop/restart, phase reversal, line endpoints, toggle interruption, curved retrigger and invalid controls, and range/clamp/crossfade behavior. These tests are authored, not executed.
- Independent Python model checked 7,800 delayed trigger-pattern cases (1–4 intervals, each 1–5 samples, 0–4 sample leading delay, loop/one-shot) against an absolute event timeline, and 6,400 reset-clock cases (1–64 sample period, reset at each of 100 offsets) against ideal pulse positions. All passed. These checks do not execute Rust or establish upstream compiled sample parity.
- Existing accelerator Python tests, catalog consistency, policy unit checks, source ratchet and local inventory passed. `dsp_accelerator.py validate` and both mandatory harness commands were attempted but the partial checkout lacks Rust tooling, Cargo manifests and Git metadata. Formatting, strict Clippy, compiled tests, ScanCode, compiled upstream comparisons, audio/runtime registration and independent allocation/deadline validation remain outstanding.
- The batch is intended for a separate review branch and must not be merged on the basis of these static and model checks alone. Run the unchanged full harness on a complete checkout.
