# Phase 1C — Expanded synthesis, texture and modulation cartridges

Phase 1B remains open for its existing full simulator and quality-harness
acceptance. Phase 1C source work can proceed in parallel, but unqualified
cartridges must not be described as production-ready. No physical hardware
is required for simulator functional acceptance.

| Priority | Upstream family | Dedicated ROVE capability | Status |
|---|---|---|---|
| 1 | Tides 2 | Quad Ramp, polyphase envelopes/oscillators | Quad Ramp and Quad Slope candidates implemented; full outputs, clock tracking and parity pending |
| 2 | Braids | Macro oscillator collection | Fixed-point pitch/folding assets and ROVE Fold eight-voice candidate implemented; other models, resampling quality and parity pending |
| 3 | Rings | Sympathetic modal/string resonator | Modal recurrence and Resonant Body candidate implemented; sympathetic strings, FM, external excitation and parity pending |
| 4 | Elements | Bow/blow/strike physical instrument | Physical Body candidate with independent bow, blow and strike; original bowed delay bank, sample exciters, stereo modulation and parity pending |
| 5 | Clouds | Granular, pitch/time, spectral and looping modes | Cloud Field candidate: original size LUT and overlap law, live grain engine; WSOLA, looping, spectral modes and parity pending |
| 6 | Beads | Grain capture and texture instrument | Grain Scatter candidate: source regular/random seed law, live grains; external clock divider, media and delay modes pending |
| 7 | Warps | Cross-modulator/vocoder | Cross Mod candidate: six source cross-modulation kernels and raw transition; vocoder, quadrature and original SRC pending |
| 8 | Tides 1 | Original function generator | Classic Tide candidate: seven original control waves, slope LUT, AD/loop/AR, freeze and end outputs; original fixed-point audio range and PLL pending |
| 9 | Stages | Segment envelopes, LFO and sequence | Segment Lab candidate: source phase-warp law and six programmable segments; remaining upstream single-segment, clock and patch modes pending |
| 10 | Peaks | LFO, envelope, percussion | Dual Motion candidate: five fixed-point free-running LFO kernels and independent resets; synced modes, envelopes and percussion pending |
| 11 | Marbles | Generative gates and CV | Random Motion candidate: original random-loop mutation and three gate masks; complete X distributions, timing and other gate models pending |
| 12 | Frames | Keyframe modulation and mixing | Frame Morph candidate: 64-keyframe DSP, eight editable cartridge slots and all six easing curves; full editor, mixer and DAC response pending |
| 13 | Streams | Dynamics and analog control modeling | Control Flux candidate: local peak detector, Gompertz optical response and Lorenz recurrence; original VCA/VCF, compressor, envelope and three-band follower pending |
| 14 | Yarns | MIDI/CV, arpeggiation and sequencing | Chord Motion candidate: original rhythm masks and five single-note arpeggio directions; MIDI ingress/egress, chord mode, tuning, voice allocation and sequencer integration pending |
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

## ROVE Resonant Body candidate

The modal path retains the 257-entry stiffness and four-decade damping tables
from the pinned Rings resources. All 514 stored binary32 values were compared
against the source decimal values. The modal plan adapts the original stretch,
Q-loss and approximate cosine pickup recurrence to the shared scalar modal bank.
The host uses four independent 16-mode voices, a bounded pulse excitation,
20-second maximum tails and a two-second note-off tail cap with final fade.
Structure, brightness, damping and pickup position are latched at each strike;
gain and stereo spread are smoothed during playback. These host decisions are
not the original Rings part-level voice allocation or excitation filter.
Native cartridge, schema, resource accounting and regression tests are wired.
Sympathetic string, string/reverb and FM modes, external input, continuous
retuning, upstream render comparisons and exact-revision qualification remain.

## ROVE Physical Body candidate

The Elements and Rings stiffness and four-decade damping tables match for all
514 binary32 values; the shared plan retains Elements' 0.8 damping scaling and
linear brightness. The original unfiltered Flow recurrence uses instance-local
random state. Four voices with up to 24 modes each mix separate procedural
contact, breath and friction/Flow excitations with causal sample-delayed
feedback. Bow, blow, spread and gain have 5 ms ramps; body geometry, brightness,
damping, position and strike are latched at note-on. Voice duration is capped at
60 seconds, note-off excitation releases over 100 ms and tails at two seconds.
These are ROVE host choices, not a complete upstream voice or bowed waveguide
port. Native cartridge and tests are wired; original sample/particle exciters,
tube, diffuser, bowed delay bank, stereo modulation, string/chord modes,
external excitation, upstream render comparisons and harness acceptance remain.

## Expanded cartridge candidates — Clouds, Beads, Warps, Stages, Peaks

Cloud Field and Grain Scatter share four-second stereo capture, a 64-grain
pool, protected read trajectories, three windows, pitch, reverse, diffusion,
feedback and deferred resume. Cloud Field uses the pinned Clouds grain-size
resource and cubic overlap law. Grain Scatter uses Beads' free-running
regular/random pulse law, including a manual-density zone. The host adapters
use ROVE's capture, interpolation and position bounds, not source buffer,
media, envelope, resampling or full effect-chain parity. Manual seed is a
rising-edge control; automatic scheduling resumes independently.

Cross Mod retains original Warps crossfade and bipolar-fold tables and
cross-modulation formulas for crossfade, fold, analog ring, digital ring,
XOR and comparator, plus the raw-modulator endpoint. ROVE maps left/right
inputs to carrier/modulator and offers internal sine/triangle carrier, smoothed
controls and a right-output raw blend. Original six-times SRC, VCA, vocoder
and quadrature modes remain pending.

Segment Lab uses the source Stages phase-warp function with a ROVE six-stage
ramp/hold/step program, explicit duration, optional loop and sustain, gate
and reset inputs, and value, phase, segment and completion outputs. It does
not yet port the complete Stages configuration and clock engine.

Dual Motion uses the original Peaks increment, raised-cosine and three wave
resources with the five free-running LFO waveform kernels. Two channels
have independently configurable rate, shape, parameter, reset phase and
level. Original clock predictor, envelope and percussion modes remain.

All five are registered native cartridge candidates with regression tests;
none is certified by an exact-revision build or simulator acceptance yet.

## Frame Morph and Random Motion candidates

Frame Morph retains the four original 1025-entry Frames easing tables,
with six interpolation modes and a bounded sorted 64-keyframe DSP bank.
The first native cartridge exposes eight editable slots, four CV outputs,
position modulation and per-channel curve selection. Duplicate timestamps
replace earlier slots; the exact endpoints are preserved. Expanded bank
editing, audio mixing, hardware VCA/DAC response and full parity remain.

Random Motion adapts the Marbles 16-value random loop mutation rule and
three source Bernoulli gate masks, with independent deterministic gate and
CV streams. It exposes internal/external clock, reset, three trigger outputs,
three held CV outputs, loop length, bias, scatter, CV correlation and uniform
quantization. CV mapping and clock scheduling are ROVE choices, not the
original X beta distributions, musical scales, divider/cluster/drum/Markov
models, jitter or ramp extraction. Both new candidates have native schema,
resource accounting and regression tests; compilation and acceptance remain
pending. Previous CI 49656342830 failed on both platforms; no logs or artifacts
were retrievable through the available GitHub interface.

## Classic Tide, Control Flux and Chord Motion candidates

Classic Tide retains all seven 2049-sample Tides 1 control waveforms and the
257-entry slope compression table. It uses floating-point interpolation of
original samples, with a ROVE sample-counted phase adapter, AD/loop/AR modes,
freeze, unipolar/bipolar CV and attack/release end ports. The original fixed-point
phase operation order, audio/wavetable modes, PLL, smoothing and flag timing
are not yet matched. A release-end event is one sample in this host adapter.

Control Flux adapts the Streams Lorenz recurrence and 257-entry time-step
resource, the 1025-entry Gompertz response resource, and the local peak
tracker. It exposes gain/color CV, peak and optical modes with host one-pole
smoothing, and chaos mode with a fixed 8 kHz host update cadence. It is not
a complete analog VCA/VCF emulation or the original compressor, three-band
follower, vactrol memory model or hardware calibration.

Chord Motion retains the 22 source rhythm masks and a bounded 12-note
arpeggiator with up, down, up/down, random and as-played ordering. The native
cartridge provides eight editable chord slots, internal/external clock,
normalized MIDI-key and velocity CV, gate duration and trigger outputs.
The host uses a programmed chord, not incoming MIDI; direct routing, actual
CV calibration, chord mode, sequencer/ties/slides, original clock divisions
and allocation/tuning remain open. No SDK or transport dependencies changed.

All fourteen listed families now have initial native cartridge candidates.
This is source coverage only, not a finished Phase 1C. Compile, harness,
interactive simulator and upstream render acceptance are still required.
