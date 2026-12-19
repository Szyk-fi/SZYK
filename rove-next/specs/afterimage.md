# ROVE Afterimage — native effect development candidate

Original stereo live-sampling processor inspired by the documented functional
feature set of the Hologram Electronics Microcosm. Public reference:
https://cdn.shopify.com/s/files/1/0920/2928/8752/files/MC_manual_WEB.pdf?v=1758908696

Reviewed all 25 pages, including the control and configuration tables.
This is not a port of proprietary firmware, a replica of the device UI,
or a claim of acoustic equivalence. Names, scheduling, signal-flow
implementation, artwork and settings are ROVE-authored.

## Implementation and capability contract

Trusted stereo effect under rove-audio, registered through the runtime SDK.
No new dependencies, no workspace or harness policy changes, no legacy edits.
Uses LiveGranular and Capture, existing TPT SVF, FDN reverb, diffusion and Ramp.
The callback never deliberately allocates, frees, locks, does I/O or copies
the full loop. All storage is prepared off-thread; undo/erase use epoch tags.
Grain scheduling is bounded to 24 active grains. Capture and playback are
sample-counted, independent of host block boundaries. Resource accounting
includes fixed capture rings, phrase layers and their generation tags, four
reverb buffers, diffusion and the processor struct.

At 48 kHz, the raw 60 s base and overdub stereo float buffers plus epoch tags
reserve 69.12 MB; capture rings add several MB. Actual allocator overhead,
maximum callback cost and target thermal behavior are not measured.
High-rate tap delays have a capacity limit inherited from Capture, so very
long tap settings can saturate at the ring capacity above 80 kHz.

## Eleven scene families, four independently configured variations

These are independently authored behavior targets, not source firmware
presets. The four variations are selected separately from the family.
The public manual provides no scheduling equations, exact timings,
internal parameter curves or source code; those decisions here are original.

| ROVE scene | I | II | III | IV |
| --- | --- | --- | --- | --- |
| Braid | alternating normal and upper octave | normal and lower octave | upper octave | multiple octaves |
| Shuffle | shuffled slices and moving filter | normal/half-speed pulses | overlapping filtered grains | layered crushed slices |
| Pitch Tide | slow-to-normal pitch motion | wide pitch motion | normal-to-fast | opposing pitch motion |
| Mist | stretched overlapping grains | randomized grain cloud | upper grains | lower grains |
| Orbit | evolving micrograin length | sub-octave motion | resonant-filter drone | envelope-linked size |
| Cascade | recurring recent fragments | phase texture | cascading fragments | pitched cascades |
| Scatter | shuffled fragments | pitched fragments | softer filtered overlap | crushed pitched fragments |
| Cutaway | spaced glitch windows | pitched interruption | filtered interruptions | coarse fragmented bursts |
| Steps | repeating source fragments | pitch-stepped pattern | filtered pattern | crushed pitch steps |
| Lattice | even taps | syncopated taps | triplet taps | offset taps |
| Refraction | filtered grain/tap blend | resonant blend | pitch-varied grains and taps | octave grain/tap blend |

Known approximation: the pitch motion is grain-to-grain rather than continuous
inside a grain; onset gating uses an envelope detector that tracks up to sixteen recent transients for onset-based scenes; it falls back to safe history reads when a complete slice is unavailable. Filtering is shared post-processing,
not an independent time-varying filter for each tap. Resampling is cubic/linear,
not a band-limited pitch shifter. These distinctions need auditory review.

## Manual control and configuration crosswalk

| Reference control/feature | Stable ROVE parameter or host action | State |
| --- | --- | --- |
| Effect selection; four variations | scene, variant | engine and UI |
| Main activity and repeat macros | activity, repeats | engine and UI |
| Time/subdivision, six intervals | bpm, division (0..5 = quarter speed, half, beat, double, quadruple, eightfold) | engine/UI; direct BPM and interval controls |
| Tap tempo / external clock | MIDI translation Tap; host tempo/transport connection | tap and 24-PPQN incoming tempo estimator; not sample-locked external phase |
| Envelope/shape | shape | engine/UI; four contour choices using three window types and a short-window variant |
| Filter and resonance | filter, resonance | engine/UI |
| Mix and effect master level | mix, effect_level | engine/UI |
| Reverb blend and four decay characters | space, room | engine/UI |
| Pitch modulation depth and frequency | mod_depth, mod_rate | engine/UI |
| Effect playback direction | reverse | engine/UI (reversed grain and overlapping reverse tap read windows) |
| Hold recent sound; toggle/momentary | hold; hold-on/hold-off actions | engine/UI; dedicated on/off controls; hold on/off |
| Looper enable | loop_enable | engine/UI |
| Loop record, close/play, overdub, stop, undo, erase | loop_command 1–6, dedicated UI actions | live state-preserving actions; repeat commands retrigger |
| Overdub undo retains initial loop | epoch tags | engine |
| Playback speed, continuous 1/4–4x | loop_speed | engine/UI |
| Stepped playback speed | speed_mode, stepped_speed | engine/UI, 8x message capped at 4x |
| Loop playback direction, level | loop_reverse, loop_level | engine/UI |
| Pre/post routing | loop_pre | engine/UI |
| Beat quantize | quantize | nearest whole recording beat; if rounding up, captures through the boundary; no external phase lock |
| Looper-only | loop_only | engine/UI; bypass effect path and preserve phrase routing |
| Burst capture | loop_burst | engine/UI; performance Record pad release closes burst capture |
| Record/play/overdub or record/overdub/play | loop_order | engine/UI |
| Loop fade duration and in/out direction | loop_fade, loop_shape | engine/UI, seam fades |
| Buffered bypass and trails | bypass, trails | engine/UI; no fresh input while bypassed; loop playback pauses |
| True relay bypass | ROVE routing/hardware bypass | physical implementation is out of DSP scope |
| Mono/stereo and instrument/line | ROVE device audio routing and gain staging | host/hardware setting, not fake DSP toggle |
| Expression pedal assignment | ROVE modulation/control binding | seven selectable destinations via CC 4 |
| MIDI CC and program change tables | afterimage_midi::cc / program | translator plus native device worker dispatch; zero-based wire PC conversion |
| MIDI channel, thru and transmit/receive clock | ROVE MIDI and transport layer | selectable receive channel and incoming tempo; output/thru and phase sync not implemented |
| Sixteen user slots, preview, copy/overwrite and loop transfer | host preset storage and MIDI action types | 16 bounded versioned files including mixed-down stereo audio, slot select/copy/save/recall/transfer; copy/save are explicit offline operations |
| Global configuration reset and full erase | host settings and confirmation flow | not implemented |
| Selector scroll direction and footswitch LEDs | native ROVE navigation and action feedback | distinct ROVE pad surface, loop status, control pages and slot workflow |

The cartridge UI uses the validated UI schema and reactive original AMOLED
artwork. The separate device shell has an Afterimage-specific performance
surface, scene pads, variation selection, loop readout, user-slot controls,
expression destination, channel, internal/external tempo, and selectable
internal stereo send. External notes can play the selected sending instrument.
The source retains direct monitoring (parallel send); the effect mix can be
set fully wet. Physical line-input capture and MIDI out/thru are device-level
work, not simulated in this cartridge.

Transport actions pass through the live engine without re-preparing it.
Commands trigger anew and are cleared from saved state. Overdub writing uses
bounded sample coverage at non-unity rates and reverse; non-integer ratios
are approximate and need listening review. Quantized closing may continue
recording after pressing Play/Stop to complete the selected beat.

Bank files contain validated release settings and 48 kHz stereo float audio,
at most 60 seconds per slot (~23 MB), across sixteen slots. Saves use a
synchronized temporary file and atomic rename, with no user-provided paths
from cartridges. Recall imports a stopped mixdown; undo history is not saved.
Copy requires a completed, non-overdubbing phrase. File and full-phrase copies
run only on the control plane; on the device render worker these explicit
operations can produce underruns with long phrases or slow storage. They are
not qualified for glitch-free performance while playing.

## Verification to run

- discovery/registry and package round-trip plus action audition
- actual stereo wet renders for all 44 variations and nonidentical signatures
- partition invariance and invalid live parameter rejection
- phrase record/overdub/undo/stop/resume/erase, nearest beat, reverse, burst, bank save/reload and state-preserving actions
- zero allocation/free instrumentation across hold and loop actions
- exact dry/soft bypass passthrough
- MIDI mapping and control-plane integration, including all 60 program slots, clock, tap and expression
- run the unmodified fast/full harness, then subjective listening, long tail
  and high-load timing tests on the real device at 48 kHz / 128 frames

The connected repository was accessible through GitHub but no Rust toolchain
or full checkout was available in the execution environment. Until CI and
listening checks pass, this is a development candidate, not qualified firmware.

## Work log

2026-12-19, ChatGPT: new Afterimage processor, original cartridge, MIDI
translation and coverage written against the active ROVE Next branch.
No protected files changed. Original first pass passed the shared macOS/Linux quality gates. The second pass adds phrase persistence, the shared control plane, device wiring, onset tracking and reverse taps. Device-specific compilation, listening and RK3588S2 validation remain pending; do not merge until the unchanged gates pass.
