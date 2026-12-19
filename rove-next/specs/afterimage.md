# ROVE Afterimage — first native effect release (candidate)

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
inside a grain; onset gating uses a simple envelope detector and recent history,
not a tracked library of note-onset slices. Filtering is shared post-processing,
not an independent time-varying filter for each tap. Resampling is cubic/linear,
not a band-limited pitch shifter. These distinctions need auditory review.

## Manual control and configuration crosswalk

| Reference control/feature | Stable ROVE parameter or host action | State |
| --- | --- | --- |
| Effect selection; four variations | scene, variant | engine and UI |
| Main activity and repeat macros | activity, repeats | engine and UI |
| Time/subdivision, six intervals | bpm, division (0..5 = quarter speed, half, beat, double, quadruple, eightfold) | engine/UI; direct BPM and interval controls |
| Tap tempo / external clock | MIDI translation Tap; host tempo/transport connection | dispatcher not wired |
| Envelope/shape | shape | engine/UI; four contour choices using three window types and a short-window variant |
| Filter and resonance | filter, resonance | engine/UI |
| Mix and effect master level | mix, effect_level | engine/UI |
| Reverb blend and four decay characters | space, room | engine/UI |
| Pitch modulation depth and frequency | mod_depth, mod_rate | engine/UI |
| Effect playback direction | reverse | engine/UI (grain direction, delay remains causal) |
| Hold recent sound; toggle/momentary | hold; hold-on/hold-off actions | engine/UI; physical momentary binding pending |
| Looper enable | loop_enable | engine/UI |
| Loop record, close/play, overdub, stop, undo, erase | loop_command 1–6, dedicated UI actions | engine/UI; repeat command after different command |
| Overdub undo retains initial loop | epoch tags | engine |
| Playback speed, continuous 1/4–4x | loop_speed | engine/UI |
| Stepped playback speed | speed_mode, stepped_speed | engine/UI, 8x message capped at 4x |
| Loop playback direction, level | loop_reverse, loop_level | engine/UI |
| Pre/post routing | loop_pre | engine/UI |
| Beat quantize | quantize | trim to completed beats at recording tempo, not exact nearest beat or engine clock phase lock |
| Looper-only | loop_only | engine/UI; post chain active for pre-routing |
| Burst capture | loop_burst | engine/UI; explicit Record and Play actions, physical press/release binding pending |
| Record/play/overdub or record/overdub/play | loop_order | engine/UI |
| Loop fade duration and in/out direction | loop_fade, loop_shape | engine/UI, seam fades |
| Buffered bypass and trails | bypass, trails | engine/UI; no fresh input while bypassed; loop playback pauses |
| True relay bypass | ROVE routing/hardware bypass | physical implementation is out of DSP scope |
| Mono/stereo and instrument/line | ROVE device audio routing and gain staging | host/hardware setting, not fake DSP toggle |
| Expression pedal assignment | ROVE modulation/control binding | host mapping pending |
| MIDI CC and program change tables | afterimage_midi::cc / program | complete translator table, host dispatch pending |
| MIDI channel, thru and transmit/receive clock | ROVE MIDI and transport layer | host integration pending |
| Sixteen user slots, preview, copy/overwrite and loop transfer | host preset storage and MIDI action types | parameter serialization via current ROVE preset format; bank UI and recorded audio serialization pending |
| Global configuration reset and full erase | host settings and confirmation flow | not implemented |
| Selector scroll direction and footswitch LEDs | native ROVE navigation and action feedback | no replica of original hardware; custom panel/readouts pending |

The current cartridge UI uses the validated UI schema and reactive original
AMOLED-style artwork. No bespoke Slint device panel or direct physical pad/MIDI
binding is claimed. Transport commands use a bounded live parameter because
the current native processor interface lacks a dedicated realtime action lane.
Commands are ignored on prepare. Overdub writing occurs at unity forward speed;
other speeds still play back the existing loop.

## Verification to run

- discovery/registry and package round-trip plus action audition
- actual stereo wet renders for all 44 variations and nonidentical signatures
- partition invariance and invalid live parameter rejection
- phrase record/overdub/undo/stop/resume/erase, beat trim, reverse, burst
- zero allocation/free instrumentation across hold and loop actions
- exact dry/soft bypass passthrough
- MIDI translator coverage, including all 60 program slots
- run the unmodified fast/full harness, then subjective listening, long tail
  and high-load timing tests on the real device at 48 kHz / 128 frames

The connected repository was accessible through GitHub but no Rust toolchain
or full checkout was available in the execution environment. Until CI and
listening checks pass, this is a development candidate, not qualified firmware.

## Work log

2026-12-19, ChatGPT: new Afterimage processor, original cartridge, MIDI
translation and coverage written against the active ROVE Next branch.
No protected files changed. Build, listening and RK3588S2 validation
remain pending; do not merge until the unchanged gates pass.
