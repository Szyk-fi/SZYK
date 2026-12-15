# Phase 1C — Expanded synthesis, texture and modulation cartridges

Phase 1B remains open for its existing full simulator and quality-harness
acceptance. Phase 1C source work can proceed in parallel, but unqualified
cartridges must not be described as production-ready. No physical hardware
is required for simulator functional acceptance.

| Priority | Upstream family | Dedicated ROVE capability | Status |
|---|---|---|---|
| 1 | Tides 2 | Quad Ramp, polyphase envelopes/oscillators | Quad Ramp and Quad Slope candidates implemented; full outputs, clock tracking and parity pending |
| 2 | Braids | Macro oscillator collection | Fixed-point pitch/folding assets and ROVE Fold eight-voice candidate implemented; other models, resampling quality and parity pending |
| 3 | Rings | Sympathetic modal/string resonator | Shared primitives exist; dedicated source port pending |
| 4 | Elements | Bow/blow/strike physical instrument | Shared primitives exist; dedicated source port pending |
| 5 | Clouds | Granular, pitch/time, spectral and looping modes | Existing texture components are not upstream parity |
| 6 | Beads | Grain capture and texture instrument | Source and resource audit, then native implementation |
| 7 | Warps | Cross-modulator/vocoder | Source audit and DSP port |
| 8 | Tides 1 | Original function generator | Distinguish original modes from Tides 2 |
| 9 | Stages | Segment envelopes, LFO and sequence | Port shared segment engine |
| 10 | Peaks | LFO, envelope, percussion | Port modes, including independent channels |
| 11 | Marbles | Generative gates and CV | Port correlated randomness, clock and quantization |
| 12 | Frames | Keyframe modulation and mixing | Port interpolation and modulation |
| 13 | Streams | Dynamics and analog control modeling | Port detector/response modes |
| 14 | Yarns | MIDI/CV, arpeggiation and sequencing | Port state and timing into shared transport |
| Review | Branches, Edges, Grids | Gate routing, chiptune, percussion patterns | GPL source distribution review before incorporation |

Analog-only modules and non-Mutable libraries remain separate candidates.
See the pinned inventory and open-dsp-inventory.tsv. A similar existing
cartridge is not equivalent to an upstream port; use original product names
rather than Mutable Instruments branding.

## Required acceptance per family

1. Pin source revision, inspect file-level license and asset notices.
2. Enumerate algorithms, modes, controls and signal ports; share primitives.
3. Implement safe bounded DSP with independent instance state.
4. Register native adapters, resource bounds, cartridge UI and App Maker
   compatibility; add release-specific tests.
5. Compare against independent upstream renders and run exact-revision
   formatting, tests, Clippy, dependency and source-size gates.
6. Run simulator playback, routing, save/reopen and independent-instance
   acceptance; record actual results. Device performance is separate.

No gate is waived because source work has started. Dependency changes and
native FFI remain subject to the existing owner approval policy.

## ROVE Fold candidate

The first Braids-derived instrument uses the pinned sine/triangle folding kernel,
with eight independent voices, velocity, channel/key note ownership, 5 ms attack
and parameter ramps, 50 ms release, and bounded deterministic voice stealing.
The oscillator runs at 96 kHz; the target 48 kHz host averages pairs of samples.
This simple decimation is not a production anti-aliasing filter. The candidate
supports 48 and 96 kHz only. Native UI, preset serialization, reservation and
regression tests are wired. Exact-revision harness, simulator acceptance and
upstream waveform comparison remain pending.
