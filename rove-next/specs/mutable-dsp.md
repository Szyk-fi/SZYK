# Shared upstream DSP program

Owner direction: reuse the Mutable Instruments DSP architecture across ROVE
instead of migrating Plaits as a standalone application first.

## Pinned upstream evidence

- https://github.com/pichenettes/eurorack/tree/f4cfa7697095a28d292bff758beb51deb49b5a86
- https://github.com/pichenettes/stmlib/tree/e3bd7c9cc00e4364166f9905c0509b6ffd0535ec
- The legacy repository's vendor/eurorack gitlink matches that Eurorack
  revision; its stmlib gitlink matches the shared library revision.
- See migration/mutable-instruments-inventory.tsv for 18 firmware directories
  with C/C++ source, including both generations of Tides. The preliminary
  license classification follows upstream README and per-module makefiles;
  individual source and bundled resource notices must still be audited.
- Legacy vendor/bridge and root build.rs already provide adapters for 14
  firmware directories (13 module families). These are reference implementations,
  not verified ROVE Next builds. Reuse their rate, block, calibration and
  parameter contracts only after review. The inventory excludes fork variants.
- Upstream README distinguishes AVR GPLv3, STM32F MIT, and hardware CC BY-SA
  3.0. Beads uses STM32H7 and has MIT notices in DSP; inspect all files.
  Branches, Edges and Grids are held for licensing review; do not copy their
  source into the proprietary product without a reviewed distribution plan.
- Original author Emilie Gillet requests derivative products avoid Mutable
  Instruments branding and recommends new module names.

## Implementation boundary

Keep ROVE's existing SDK, transport, graph, storage, lifecycle and quality
harness. Do not copy upstream hardware drivers, display UI, bootloaders,
flashing or calibration code into the audio runtime. The shared primitive
layer belongs to rove-dsp (no_std, no allocator, no dependencies, safe Rust).
Module-specific voice, scratch memory and resampling belong in rove-audio.
Trusted host registration belongs in runtime. Cartridge and App Maker
authors may access only explicitly validated engine capabilities, never
arbitrary pointers, native code or firmware binaries.

First slice: stmlib random generator, gate flags, HysteresisQuantizer2,
HysteresisFilter, PolyBLEP and integrated BLEP, and additive parameter
interpolation. Original MIT notices preserved. The random generator is
instance-owned (upstream global state is unsuitable for independent
cartridges). Float unit conversion preserves upstream rounding to 1.0.
Normalized quantizer input, bounded hysteresis, invalid-value rejection,
and explicit finite interpolation lifetime are deliberate host contracts.
Interpolation does not replace ROVE's existing exact-endpoint Ramp.
Tests use formula-derived reference vectors; independent full C++ DSP
reference renders remain a separate gate.

## Migration order

1. Shared stmlib oscillators, filters, delay interpolation, LUT units, FFT,
   resampling, allocation-free memory interfaces and voice utilities.
2. Synthesis: Plaits and Braids; then shared resonators, Rings and Elements.
3. Texture/processing: Clouds and Beads; Warps, Streams and effects.
4. Modulation/control: both Tides generations, Stages, Peaks, Marbles,
   Frames and Yarns, using shared ROVE transport and graph where appropriate.
5. Analog-only modules: original digital equivalents with measured transfer
   functions where relevant; no claim to import nonexistent firmware DSP.
6. License-reviewed AVR functions: Branches, Edges and Grids. Consider
   independently designed equivalents or compliant distribution only after
   owner review; no automatic license exemption.
7. App Maker primitives, native cartridge surfaces, interoperation and
   independent reference renders for every migrated engine.

Do not rewrite all firmware one module at a time without sharing reusable
primitives. Preserve algorithm semantics, dual outputs, model indices,
gate transitions and original sample-rate assumptions. Every engine needs
per-instance RNG, scratch memory and state, bounded event queues, explicit
ports and stable parameter metadata. Exact block sizes, conversion latency,
sample-rate handling, model changes and resource cost must be validated.

## Native upstream build alternative (not approved)

Compiling upstream C++ with a single audited adapter may accelerate the
large synthesis engines relative to a Rust port. Existing root C++ bridges
are useful for independent comparison but are not an approved runtime FFI.
A new native adapter/build dependency, any Cargo changes, native memory
safety and real-time instrumentation, and any Rust FFI safety exception
require explicit owner review. Do not bypass these by putting C++ in an
unreviewed build script. Until that review, continue safe-Rust primitives
and upstream evidence collection. No harness change is part of this slice.

## Acceptance

Per primitive: formula vectors, invalid inputs, deterministic state,
partition invariance where applicable. Per full module: compare against
pinned upstream C++ for all supported models, main/aux channels, parameter
sweeps, note/gate behavior and state isolation; include native block
adaptation and 48 kHz host latency. Assert no callback allocation, locks or
IO; measure worst-case and percentiles at 48 kHz / 128 samples (2.667 ms)
on target RK3588S2, with multiple active instances. Test cartridge install,
suspend, restore, automation, and routing. No completion or performance
claim based solely on a successful compile.

## Existing primitive compatibility slice

Source inspected at the pinned stmlib revision above: `dsp/filter.h`
(`Svf::set_g_r`, scalar `Process`) and `dsp/delay_line.h`
(`Reset`, `Read(float)`, `Write`). Copyright 2014 Emilie Gillet, MIT.
The reference fixtures are numeric outputs, generated by evaluating those
scalar equations with an explicit f32 rounding after each arithmetic step.
They are not a compiled upstream C++ render or a bit-exact Rust execution.

- `crates/rove-dsp/src/filter.rs`: existing TPT SVF is algebraically
  equivalent for matched g and damping; ROVE uses f64 intermediates and
  sanitizes nonfinite/subnormal state. Upstream normalized bandpass requires
  multiplying the band output by damping. Upstream coefficient approximations,
  multimode mixes, extreme Q and vectorized resonators are not covered.
- `crates/rove-dsp/src/delay.rs`: forward write cursor is equivalent to
  upstream backward write cursor under read-before-write ordering; upstream
  `WriteRead` has different timing. ROVE requires causal delay >= 1 sample,
  rejects out-of-range feedback and sanitizes signals. Hermite and allpass
  are not implemented by this primitive.

New reference fixtures in `crates/rove-dsp/tests/fixtures/` exercise 768 SVF
frames (six coefficient pairs; low/band/high outputs) and 384 delay frames
(three feedback values; fractional and maximum delays, cursor wraps), with
impulse, silence and deterministic noise input. A separate numerical model
of the current ROVE equations was compared against these vectors: maximum
absolute differences 5.289912e-6 for SVF and
1.490116e-8 for delay. The integration test
`stmlib_reference.rs` consumes those fixtures, with tolerances 5e-5 and 1e-6
respectively. Rust test execution is pending; these numerical comparisons
are not a substitute for the shared harness or upstream C++ comparison.

Confirmed dependency paths at the pinned Eurorack revision:

| Upstream consumer | Reuse or missing capability |
| --- | --- |
| `plaits/dsp/engine/virtual_analog_engine.cc` | Existing parameter interpolator and BLEP helpers; variable-shape oscillators, hard sync and scratch buffers still need a port. |
| `plaits/dsp/engine/engine.h` | Semitone LUT, bounded per-instance scratch allocator and main/aux rendering contract required. |
| `plaits/dsp/physical_modelling/modal_voice.h` | Dedicated resonator SVF; generic SVF is a starting point, not a complete modal port. |
| `rings/dsp/resonator.h` | Direct stmlib SVF dependency; reuse shared filter after mode-count, coefficient and multi-resonator tests. |
| `clouds/dsp/fx/diffuser.h` | Eight effect-engine delay lines; shared linear delay alone does not reproduce the diffuser/allpass network. |

Next implementation order: exact safe Hermite LUT and delay interpolation,
allpass, semitone conversion and bounded scratch contract, then variable
shape/sync oscillators. Keep full-module reference comparisons separate.
No runtime code, dependencies or policy changes in this compatibility slice.

## Cubic interpolation and allpass slice

Source: pinned stmlib `dsp/dsp.h` (InterpolateHermite, copyright 2012)
and `dsp/delay_line.h` (ReadHermite and Allpass, copyright 2014),
Emilie Gillet, MIT; notice retained in stmlib.rs. The shared cubic helper
uses the upstream f32 polynomial order. LUT coordinates are explicitly in
samples, with checked guard taps; callers translate normalized phase.
The delay cursor reads before writing and only accepts 2..=len-2 for
four-tap Hermite so all taps are causal. The integer allpass uses the
upstream feedback sign and requires a finite coefficient of magnitude
below one. Invalid controls do not advance the cursor. Linear-delay
semantics are unchanged. No allocation, FFI or new dependency is added.

Regression tests cover cubic values, guard boundaries, fractional impulse
and wrap, allpass impulse sign and energy, and rejected controls. Native
Rust compilation and full harness verification remain required. These
are analytic primitive tests, not full module reference renders.

## Pitch and scratch slice

The pinned `dsp/units.cc` tables contain 256 values each; preserve their
f32 bit patterns in the dependency-free pitch module. The bounded safe
conversion follows upstream `SemitonesToRatioSafe` in +/- 120-semitone
groups, with a host limit of +/- 960 semitones (seven reductions maximum).
The fractional index is truncated, not interpolated. The standalone
numeric sweep covered 122881 half-table-step values from -120 to +120
semitones, with maximum error 0.195539 cents against equal temperament.
This is formula/LUT evidence, not Rust test execution.

`rove-audio::scratch::Scratch` is an original typed replacement for the
upstream raw buffer allocator contract. Caller-owned f32 storage is
borrowed in disjoint regions, with checked capacities, checked pair
sizes, no hidden clearing, and no allocation during reservation. A failed
reservation leaves the remaining capacity unchanged. Engines must prepare
and budget their storage off-thread and initialize reused regions.
Non-f32 persistent state belongs to separately typed engine fields.
There is no cartridge-facing pointer or new dependency. Full engine
integration, actual allocator instrumentation and reference renders
remain open. Run the existing full quality harness before acceptance.

## Variable-shape audio oscillator slice

Ported the audio-output path of pinned Plaits
`dsp/oscillator/variable_shape_oscillator.h` (2016 Emilie Gillet, MIT).
Preserves triangle/saw/square morph, frequency-dependent width constraint,
two-sample BLEP/BLAMP and master/slave reset correction. This is a new
shared primitive, not a replacement for existing oscillator users.
The host supplies validated per-sample controls rather than implicitly
interpolating a block. Frequency range is 0..=0.25 cycles/sample;
zero master disables sync. Width is guarded by a minimum 0.001 margin
at zero/near-zero frequency, edge times are clamped for abrupt modulation,
and the wrap/crossing work is bounded. The delayed output starts at -1
as in the source initialization. The phasor/phase-distortion output
template is not ported. Full upstream C++ render comparisons, spectral
alias measurements, modulation smoothing and integration are outstanding.
The tests cover an analytic saw vector, reset timing, validation,
frequency-dependent width, partitioning and deterministic state.

## Shared modal resonator and excitation slice

The pinned Rings and Plaits resonators use 64 and 24 modes respectively.
The new scalar `modal` module adapts their bandpass SVF recurrence and
stmlib's fast tangent approximation, preserving separate main/aux sums
with index-based mode identity. It uses f64 coefficients and state for
high-Q numerical stability; this is not bit-exact upstream DSP.
Mode plans support up to 64 caller-prepared modes. Q is bounded to
0.5..=3000000, normalized frequency to 0.000001..=0.499, signed gain
to +/- 1. Plan replacement preserves surviving index state and clears
removed/new modes; de-clicking and modulation smoothing are host work.
The shared stretch/Q-loss layout accepts explicit stiffness and pickup
gains instead of importing module-specific tuning tables. It stops
at the first unsupported partial, unlike Plaits' attenuated clamp.
The independent seeded noise and one-sample strike exciter is an original
utility, not the complete upstream mallet, bow, blow or strike models.
Regression tests cover scalar impulse math, decay, dual outputs, state
isolation, layout, capacity, validation, retuning and excitation.
Native build, upstream reference rendering and target benchmarks remain
required. Rings/Elements/Plaits cartridge integration is not yet complete.

## Shared string/waveguide slice

The pinned Plaits string and string voice sources were reviewed for
delay-loop topology, damping, dispersion, excitation and pitch bounds.
The new waveguide is an original bounded Karplus-Strong utility, not
a full port of those algorithms. Caller-owned f32 delay storage is
exclusively borrowed per voice, initialized off the callback, and
reused with the shared delay cursor. Linear fractional reads are used
inside the feedback loop to avoid cubic interpolation overshoot.
Feedback is below unity, damping is a two-tap convex blend, dispersion
is an optional first-order allpass, and the loop write is bounded.
The voice exposes the delayed signal and independent dry excitation,
including a finite seeded noise burst and external excitation.
Nominal frequency conversion does not compensate filter phase delay.
The full Plaits damping compensation LUT, curved bridge, stochastic
dispersion, low-frequency resampling, smoothed control changes and
exact upstream comparison remain open. No module-level parity or
hardware timing claim. Regression tests exercise integer/fractional
impulses, decay, damping, dispersion, deterministic plucks and rejected
controls. Native harness execution remains required.

## Shared spectral transforms (review candidate)

Extract the existing control-side FFT into a shared prepared complex
transform; preserve the single-sided Spectrum API, window scaling and
analysis consumers. The inverse uses positive exponential sign and 1/N
normalization. A separate STFT helper provides periodic Hann analysis,
editable full complex bins and weighted overlap-add synthesis with
a fixed hop dividing the window. It consumes each analyzed frame once,
rejects invalid synthesis sizes and nonfinite/oversized bins, and
requires callers to preserve conjugate symmetry for real output.
Startup and end padding are caller responsibilities. Construction
allocates on the control plane; transforms reuse prepared storage.
The existing policy keeps FFT off the callback until a reviewed
real-time path and timing evidence exist. No new dependency or policy
change. Direct DFT, inverse roundtrip, reconstruction, frame lifecycle
and invalid-input tests are included, but native harness execution is
still required. No claim of Clouds/Beads/Warps parity.

## Fixed-rate sample conversion (review candidate)

Original prepared stereo windowed-sinc converter with 128 taps and 256
fractional phases plus endpoint, linearly interpolated phase kernels,
per-phase DC normalization and a 0.9 Nyquist guard. Supports 8–192 kHz
within a 4:1 ratio in either direction. Output count uses exact rational
ceil rounding and the existing media frame cap; sample positions use
integer arithmetic without accumulated drift. Endpoint extension is
explicit, equal rates copy exactly, and conversion never silently clips
overshoot. Caller handles peak normalization or clipping before creating
a bounded Sample. Existing sample-player interpolation is unchanged.
The offline API is not a streaming or callback resampler. A direct
numerical model of 48-to-24 kHz conversion measured RMS 7.071063e-1
at 3 kHz and 1.561144e-6 at 18 kHz, excluding edge transients.
Native regression tests and harness remain unexecuted. Streaming phase
continuity, arbitrary pitch ratios and legacy parity are separate work.

## Immutable sample granular engine (review candidate)

Reviewed pinned Clouds granular_sample_player.h: a 64-grain bounded
pool, scheduling, playback-ratio control, envelopes and stereo spread.
The ROVE implementation is original and reuses validated immutable
Sample storage and instance-owned stmlib Random. Supports 64 concurrent
grains, explicit triggers and fixed-period scheduling, deterministic
position/rate/pan jitter, probabilistic direction reversal, triangular,
Hann and parabolic envelopes, stereo balance and source-rate correction.
All grains wrap at the immutable sample boundary. Existing grains retain
their controls; a full pool drops and counts new requests. The render
path uses fixed storage and prepared Hann weights, no heap allocation
by design. Output is an unnormalized sum; host gain staging is required.
Linear playback interpolation is not a band-limited pitch shifter.
Live capture ring, freeze/unfreeze, recording-head safety, density
normalization, quality tiers and Clouds/Beads reference comparison
remain unimplemented. Tests cover envelopes, direction/wrap, fractional
speed, state isolation, capacity, validation and deterministic scheduling.
No native Rust execution or callback instrumentation has been performed.

## Live granular capture (review candidate)

A prepared stereo ring uses absolute u64 frame identities, rejecting
unwritten and overwritten samples. Live grains share prepared envelope
functions with immutable playback. Endpoint trajectory checks protect
both interpolation taps and account for recording-head advancement.
No future data is promised. Freeze stops recording, not playback;
unfreeze rejects a transition that would invalidate active grains.
Reads precede writes. Up to 64 grains, forward/reverse speed, explicit
triggers, gain/pan, optional summed-envelope normalization and delayed
wet feedback bounded to 0.95 with capture clipping are implemented.
Independent endpoint checks covered 521640 cases with 0
unsafe acceptances in a discrete model. This is not native execution.
Automatic live density scheduling, de-clicked transitions, band-limited
pitch shifting and upstream reference parity remain open. No callback
allocation instrumentation or hardware timing is claimed.

## Live texture scheduling and diffusion (review candidate)

A prepared Texture wrapper adds fixed-period live grain attempts with
seeded delay/pan/direction jitter, explicit rejection counters and
automatic deferred unfreeze. It stops new triggers while an unsafe
remaining trajectory blocks recording resume. Existing grains finish
naturally. Dry/wet mix and diffusion controls are sample-ramped;
recording itself is not crossfaded. Optional four-point cubic capture
reads reuse stmlib Hermite and fall back to linear interpolation when
guard samples are outside history; overshoot is clamped. Neither mode
is band-limited. Eight prepared allpass stages (four per channel)
reuse the shared DelayCursor; this original diffusion topology is
not the upstream Clouds diffuser or a complete reverb. Feedback remains
inside the granular capture loop, before diffusion. Tests cover guarded
reads, impulse energy, deterministic scheduling, resume and controls.
The independent 48000-frame static-coefficient impulse model retained
energy 1.000000000 left and 1.000000000 right.
No native Rust execution or callback instrumentation is claimed.

## Phase distortion and nonlinear transfer primitives (review candidate)

An original continuous piecewise-linear phase warp with a movable
half-cycle breakpoint, phase modulation in cycles, independent phase
state and quadrature sine output reuses the prepared MSFA sine lookup.
The table can be shared immutably across voices. This is not the
upstream variable-shape phasor output template or a complete model.
Hard clipping, cubic soft clipping, triangular folding, bias, drive,
dry/wet and ring modulation are original bounded memoryless processors.
Neither distortion nor nonlinear processing is band-limited; smoothing
and oversampling are separate requirements. The numerical fold model
checked 65537 positive/negative pairs across the drive range, with
maximum symmetry error 0 and peak 1. Native tests are
not yet executed. Tests cover phase endpoints, quadrature, state
partitioning, transfer symmetry, bounds and invalid controls.

## Prepared nonlinear oversampling (review candidate)

Original streaming 2x and 4x stereo FIR oversampler around the shared
memoryless Shaper. Blackman-windowed sinc interpolation uses polyphase
evaluation; the decimator uses the same normalized low-pass filter.
There are 129 or 257 high-rate taps with cutoff 0.85 of host Nyquist.
Both filters together have fixed 64-host-frame group delay. Dry mix
inside Shaper also traverses the filters; a zero-latency bypass is
not provided. Separate stereo histories are preallocated, coefficients
are shared, and the factor is fixed for the prepared instance.
No allocation or transcendental calls in tick by design. Overshoot,
latency compensation and abrupt parameter changes require host handling.
An independent numerical model of 7 kHz hard-clipped input at 48 kHz
reduced its 13 kHz spur by approximately 65.1 dB at 2x and 43.2 dB at 4x,
relative to the non-oversampled shaper. These are selected-tone results,
not a broadband ranking or guarantee. Native tests, callback allocation
instrumentation and target CPU timing remain pending. The tests cover
impulse latency, DC, stereo isolation, reset, partitioning and alias
reduction. This is not arbitrary-ratio streaming conversion.

## Advanced physical excitation (review candidate)

Original finite parabolic mallet contact pulses, filtered noise bursts,
continuous breath noise and velocity-dependent bow friction. Independent
contact and breath PRNG streams isolate trigger effects. Explicit
durations, accent, noise blend, brightness, bow velocity and pressure
are validated; individual sources and a conservative mixed output are
available. The bow transfer is memoryless with peak traction at slip
magnitude 0.25, not a coupled stick-slip solver. Surface velocity must
be supplied by the host using an explicit causal feedback connection.
Contact re-triggering and parameter changes are not de-clicked. No
upstream Elements exciter parity or calibrated acoustic model is claimed.
A numerical friction sweep covered 65537 pairs and a separate modal
impulse calculation yielded peak 2.292998e-1 and maximum
tail 3.957751e-7 after frame 4096. Tests include contact duration,
independent noise streams, friction validation and integration with the
existing modal bank. Native execution and callback measurement remain
pending.

## Polyphonic modal instrument (review candidate)

The new trusted rove-audio Processor combines the shared modal bank
and physical exciter in eight fixed voices, with Wood, Metal and Air
presets. Each model prepares eight or fewer partials for every MIDI
key off-thread at 32–192 kHz; unsupported high partials are omitted.
Modal coefficient approximations affect high-note tuning. Wood/Metal
use finite contact events; Air adds sustained filtered breath noise.
This is an original playable DSP candidate, not an upstream instrument
port or a coupled bowed-string solver. Held voices remain allocated
until note-off, then fade over 200 ms. New notes are rejected and
counted at capacity rather than cutting an active note. Preset changes
affect subsequent notes only. MIDI channel-specific note-off and
all-notes-off, normalized gain/brightness/spread IDs 0/1/2, smoothed
base values and signed modulation are included. Stereo processing
cross-mixes the independent modal sums; tick_ports exposes them before
stereo spread. Direct port rendering does not advance the spread ramp.
No runtime factory, UI, cartridge manifest, persisted preset selection
or hardware MIDI adapter is included yet. Tests cover voice lifecycle,
model identity, rates, deterministic partitions and allocation-counter
instrumentation. The native harness and hardware benchmarks have not
been executed; the implementation remains a review candidate.

## Modal cartridge registration (review candidate)

The trusted runtime registers modal_instrument version 1 as a MIDI
instrument. ROVE Modal release 1 has a synth icon and a single generic
UI page for model, brightness, stereo spread and gain. Model local ID 3
accepts the full index range 0..=2, with thresholds 0.5 and 1.5 selecting
Wood, Metal and Air for future notes. It does not accept modulation.
IDs 0/1/2 retain their normalized ranges and 5 ms smoothing. The factory
restores settings before preparation. Existing active notes survive
live model selection; a checkpoint does not serialize sounding voices.
The package is data-only and can use the existing trusted installer.
Tests cover schema, capabilities, settings roundtrip, instance
independence and factory MIDI rendering. No custom visualizer, host
launch test, device audio or hardware MIDI validation is claimed.
Native quality gates remain unexecuted; no manifest dependency or
harness changes.

## Modal reactive presentation (review candidate)

ROVE Modal release 2 preserves release 1 and engine schema version 1.
The data-only UI uses the existing amber theme, one page with four
physical encoder/touch controls, eight output FFT-bin bars, peak
meter and two control-bound bars. Artwork fits the bounded 1000-unit
scene. These are output-spectrum measurements, not isolated physical
modal amplitudes; the renderer supplies existing preview telemetry.
Portrait and landscape use the shared mobile shell. No dedicated
performance-pad graphics or custom native renderer is added. Existing
performance bus routes supply notes independently of focus. At eight
active voices, note rejection can unsubscribe the bus destination;
voice stealing remains a separate design requirement.

The host regression installs both immutable releases, verifies newest
release discovery, changes controls through the generation-scoped
shell, rotates, exercises a three-note performance chord, verifies
independent instances and release tails, and restores a whole-host
snapshot without resurrecting held notes or bus subscriptions.
The test is authored but unexecuted; native Rust and hardware validation
remain required. No quality policy or dependency change.

## Modal saturation and Texture cartridge (review candidate)

Modal now accepts valid notes at saturation, retriggering an existing
held channel/key or choosing a free, oldest released, then oldest held
slot. The stolen count is separate from actual rejected notes. A 5 ms
blend from the previous output sample to the new voice reduces abrupt
replacement discontinuities; it is not a full old-voice crossfade.
The host test now exercises an over-capacity performance chord.
Stolen held notes do not automatically resume when newer notes release.

TextureEffect wraps the prepared live granular engine in the SDK
stereo effect interface. Four seconds of capture memory are prepared
at the host rate; eight live controls cover mix, grain size, density,
history position, speed, feedback, diffusion and freeze. Mix, feedback
and diffusion ramp over 10 ms; grain settings apply to future grains.
Cubic interpolation is enabled, with fixed stereo spread and a 15%
reverse probability. History is not serialized. Restoring a frozen
preset freezes an empty buffer; unfreeze to record fresh material.
The data-only ROVE Texture release 1 has one page, ice theme, output
FFT telemetry and freeze/position indicators. No new dependencies
or harness changes. Tests are authored for allocation counting,
partition invariance, freeze, parameter validation and factory
roundtrip; native execution and real-time target benchmarks remain
outstanding.

## Polyphonic phase-distortion instrument (review candidate)

ROVE Phase uses eight fixed voices, a shared prepared sine table,
independent carrier and modulator phases, continuous phase distortion,
phase modulation, per-voice wavefolding and velocity-sensitive ADSR.
Direct synthesis at four times the host rate feeds a shared 257-tap
FIR decimator with 32 host frames of group delay. This avoids
upsampling a previously aliased oscillator but cannot remove aliases
already generated at the internal rate. Modulator frequency is capped
at 0.25 cycles per internal sample. Five normalized live controls
accept modulation; the ratio is smoothed and attack/release apply
to new notes. Decay and sustain are fixed (100 ms and 0.8).
Repeated keys retrigger; released voices are preferred for stealing,
then oldest held voices. A 5 ms sample-value blend reduces replacement
clicks, not a full voice crossfade. The runtime exposes eight controls
and a data-only magenta reactive cartridge, release 1. Tests cover
decimator impulse/DC, channel isolation, MIDI saturation, release,
partition invariance, callback allocation counts and registry
roundtrip. Native tests, actual audio and target timing are unverified;
no dependency or harness changes. This is not a full upstream Plaits
model or a claim of broadband alias-free synthesis.

## Tuned polyphonic string instrument (review candidate)

ROVE String uses eight preallocated waveguide voices, finite contact
and noise excitation, deterministic voice replacement, note release,
and stereo placement. The detached WaveguideState invalidates delay
history in constant time without clearing storage during note-on;
the original borrowing wrapper retains its explicit clearing behavior.
Synthesis at four times the host rate reuses the 257-tap SynthDecimator
with 32 host frames of group delay. The fundamental phase condition
accounts for fractional-delay interpolation, damping and allpass
dispersion. An independent double-precision sweep of 19200 combinations
found maximum phase residual 1.78e-15 radians and minimum delay 6.76
internal samples. This is a mathematical check, not measured tuning.
Tuning and feedback computations use bounded transcendental operations
at note-on, not in the sample loop; target timing remains unmeasured.
Decay is a nominal feedback target: damping and interpolation add
frequency-dependent loss. Dispersion is always enabled in this model.
Gain and stereo spread are smoothed live controls; the six remaining
controls affect new notes only. Repeated notes and stolen voices use
a brief sample-value transition rather than full voice crossfading.
ROVE String release 1 is a mint reactive, eight-control native
cartridge. Four regression tests cover stale-buffer invalidation,
phase compensation, saturation, partition invariance, allocation
instrumentation and factory serialization. Native execution and
hardware audio testing remain outstanding; no harness or dependency
changes. This is not a full bowed-string or upstream Rings model.

## Streaming spectral effect (review candidate)

ROVE Spectral uses two independent prepared 1024-point periodic Hann
STFTs, 256-frame hops and weighted overlap-add reconstruction. The
streaming wrapper has 1024 host frames of latency, including its dry
path. Initial incomplete overlap output is suppressed. A captured
complex spectrum advances using measured inter-frame phase differences
with bin-center rotation as a fallback; a four-hop transition blends
freeze and live spectra. This is a phase-evolving freeze, not a full
phase vocoder or a pitch-tracking harmonizer. The editor preserves
conjugate symmetry and real DC/Nyquist. Cutoff, tilt, three-bin magnitude
blur and periodic integer-bin comb masking modify the spectrum.
Spectral feedback is a bounded convex blend with rotated prior output,
not a time-domain feedback loop; prior feedback is not re-masked.
Mix ramps over 10 ms; remaining non-freeze settings apply at hop
boundaries. Spectral output can overshoot; host output protection and
graph latency compensation remain separate. Capture and feedback state
are not persisted; a restored freeze setting initially captures silence.

An independent NumPy streaming model reconstructed neutral input with
maximum absolute residual 3.33e-16 at the 1024-frame delay and preserved
a frozen 750 Hz, 0.2-amplitude tone at RMS 0.141421 during silent input.
These results verify the model, not compiled Rust. Four DSP regression
tests plus a runtime cartridge test cover reconstruction, matched
dry latency, freeze release, masking, stereo independence, partition
invariance and allocation instrumentation. ROVE Spectral release 1
uses an eight-control reactive ice presentation and the native effect
registry. Native harness, callback timing and listening tests remain
unexecuted. FFT work is now scheduled in hop-boundary bursts; target
deadline compliance must be measured before promotion. No dependency
or harness changes.

## Dual-input morphing and vocoder (review candidate)

Morph provides independent stereo A/B input pairs with continuously
interpolated algorithms: crossfade, ring modulation, unipolar AM,
B-amplitude-controlled wavefolding and twelve-band vocoding. A drives
the analysis envelopes; B is the synthesis carrier. Each channel has
separate filter and envelope states, with logarithmically spaced
120 Hz–10 kHz bands and Q=2. All filter states advance across algorithm
changes. Outputs are bounded, and extreme vocoder levels can clip.
Ring modulation and folding are not oversampled in this version.

The existing stereo graph sums incoming edges into a single stereo
bus. ROVE Morph release 1 therefore uses the native single-bus
adapter with an explicit internal mono harmonic carrier, not an
external sidechain. The carrier spans 0.1–2000 Hz and has four
harmonic components; external stereo B is available only through the
concrete DSP core. The cartridge exposes eight persistent controls
and uses the standard reactive amber UI. Mode, depth, carrier
frequency, harmonic blend, mix and gain use 10 ms ramps. Vocoder
attack/release are approximate one-pole time constants. Four controls
support signed modulation offsets. No new graph routing, dependencies
or harness policy changes.

An independent scalar filter-bank model at 48 kHz measured RMS
0.822867 for a 440 Hz modulator and matching carrier (clipped at
unity), versus 0.111917 with an 8 kHz carrier: -17.33 dB relative.
This is one selected-tone check, not an intelligibility or frequency
response benchmark. Four native regression tests cover independent
inputs, algorithm blending, vocoder response, callback allocator
instrumentation, block partitioning and cartridge restoration.
Native compilation, listening tests and hardware timing remain
unverified. External sidechain routing requires a separately
validated multi-port audio graph.

## Super Synth workspace (review candidate)

The trusted SuperSynth control-plane workspace reuses seven existing
cartridge processors: Modal, Phase, String, Texture, Morph, Spectral,
and a shared ADSR utility packaged as Super Synth Envelope. It prepares
a separate candidate Host, requiring exact installed package releases.
Instrument layers feed Texture, then Morph, then Spectral, with only
the last effect contributing directly to the master. Layer gain uses
engine gain because existing cable sends are pre-fader. The serial
chain begins neutral; Spectral still adds 1024 frames of latency.
Morph uses its internal carrier, not an external stereo sidechain.

One performance chord feeds explicitly enabled layers and drives the
shared monophonic envelope gate. Existing block-rate CV routes add
envelope modulation to Modal brightness and Phase fold. Eight macros
map normalized controls across layers/effects: Tone, Motion, Texture,
Morph, Blur, Freeze, Width and Master. The view reports mixed values
after direct control edits. Multi-target updates pre-read base values
and attempt rollback on rejection; this does not restore ramp history.
The renderer-neutral view exposes layer state, per-engine controls,
peaks, effect controls, macro values and envelope level in both
orientations. It does not create a new native graphical screen or
install a standalone Super Synth cartridge. The host can be handed to
the existing host UI; dedicated front-end/protocol binding is pending.

Recovery uses the existing exact-release Host snapshot and validates
the workspace topology, monitors and modulation routes. Parameters
and gain persist, not held notes, effect capture, or enabled layer
subscriptions. Rearm desired layers after restoration. Tests cover
package validation, macro mappings, mixed values, orientations,
layering, modulation, snapshot recovery and invalid topology. They
are authored but unexecuted. Native quality gates, CPU admission,
measured latency and target deadline verification remain outstanding.
No dependency or harness changes.

## Super Synth native preview connection (review candidate)

The dedicated super describe/stream commands expose real normalized
workspace controls and eight virtual macro-to-target mappings. The
existing bounded ROV1/ROV2 pull transport renders 1024 frames per pull
in 128-frame host blocks. The stream validates every input and rejects
duplicate fields, unknown controls, nonfinite values, and fractional
layer subscriptions before applying updates. Unchanged snapshot values
do not restart ramps. Processor rejection terminates the stream rather
than claiming atomic DSP rollback.

The macOS preview launcher adds Super Synth as a trusted workspace,
with the shared waveform/spectrum, performance pads, computer keyboard,
MIDI input, and eight bottom navigation pages (Macros, Modal, Phase,
String, Texture, Morph, Spectral, Envelope). Macro fanout uses mapping
rows from the runtime; the wire receives only real normalized controls.
Direct changes update the displayed macro's first target and mixed
indicator without altering its other destinations. Layer enable is an
integer selector. Ordinary cartridge and rack behavior is retained.
The native installer now checks the manifest id/release rather than
assuming a source filename denotes release 1, without overwriting
installed releases. The preview stream is a distinct disposable
workspace, not the persistent SessionStudio host. Dedicated preset
browser, save/load UI, custom modulation matrix, and device
latency/CPU verification remain pending. A transport regression is
authored for validated updates, layer activation, and PCM rendering.
Native Rust and macOS builds remain unexecuted in this environment.
