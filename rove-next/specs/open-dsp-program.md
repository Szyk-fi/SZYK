# Expanded open-source DSP source program

Owner direction: broaden the shared Mutable Instruments migration to the
entire useful open-source instrument ecosystem. This is a source inventory,
not an assertion that third-party code is already built or cleared.

See migration/open-dsp-inventory.tsv for 30 repositories beyond the existing
18-directory Mutable firmware inventory. Each has a candidate, review,
reference, or partial-port disposition. Licenses are preliminary, not legal
clearance. Verify each file, dependency, notice, preset and asset at an exact
revision before shipping. Unspecified licensing is not permission.

## Priority for a commercial ROVE

1. Shared stmlib and permissive DSP primitives; Bastl Kastle 2 and Plinky
   software, DaisySP MIT subset, O_C Phazerville MIT subset.
2. Google MSFA Apache 2.0 FM engine (separate from GPL Dexed wrapper).
   Preserve Yamaha DX7 SysEx compatibility, six operators, 32 algorithms,
   fixed/ratio tuning, feedback, envelope rates and levels. Build per-instance
   tables/state and voice management before exposing an instrument.
3. Signalsmith DSP/Stretch for DJ and Sampler, sfizz BSD core for SFZ.
   Audit bundled dependencies; measure real latency, CPU, and streaming IO.
4. Soundpipe/sndkit and physical-model libraries, with a specific file audit.
5. GPL and mixed-license candidates (LXR, Surge, Rack ecosystem, Deluge,
   norns, etc.) require an owner-approved licensing/distribution plan or an
   independently designed equivalent. A process boundary is not automatic
   GPL exemption. VCV Rack has a non-commercial plugin exception and separate
   commercial licensing; individual module licenses also matter.
6. Erica DIY, Yocto and Nava are primarily hardware/circuit and sequencer
   references. Audit firmware and hardware independently; analog sound
   paths need digital modelling, not a claimed direct DSP port.

Plinky LICENSE.md explicitly distinguishes MIT project software, original
licenses for third-party code, CC BY-SA 4.0 graphics, and CERN-OHL-P v2
hardware. It requests distinct derived product branding. Bastl Kastle 2
has MIT source; the original Kastle repository describes CC BY-SA.
Do not reuse product branding, protected artwork or unlicensed patches.

## First implemented non-Mutable slice

rove-dsp/src/msfa.rs adapts UnpackPatch from
https://github.com/google/music-synthesizer-for-android/blob/f67d41d313b7dc85f6fb99e79e515cc9d208cfff/app/src/main/jni/patch.cc
with original Apache notice and copied COPYING in licenses/msfa-APACHE-2.0.txt.
The decoder converts packed 128-byte voices to the original 156-byte
MSFA layout, validates parameter ranges, and accepts a complete 4104-byte
32-voice Yamaha-format bulk SysEx bank only after framing, 7-bit data,
checksum and all voices validate. Reserved/out-of-range fields are rejected
rather than repaired. No heap allocation, unsafe code, dependencies, assets
or arbitrary MIDI execution. The tests use synthetic fixtures, not a factory
preset bank. Single-voice SysEx, file/browser integration, voice synthesis,
independent C++ comparisons, and native audio remain pending.

## Architecture gate

The current safe Rust DSP layer and host capability boundary remain intact.
Native C++ libraries, CLAP/LV2/plugin hosting, shared-library dependencies
and GPL distribution decisions require separate owner review. Keep catalog
metadata out of the trusted executable engine registry until a real engine
passes parity, allocation, resource, and hardware deadline gates. Preserve
existing Foundry and Sampler work. Do not copy entire projects or add
third-party native build scripts just to increase the apparent module count.

## Scalar MSFA FM core

Ported the upstream 32 six-operator routing tables, scalar Q24 operator gain interpolation, fixed-point sine lookup and two-sample feedback from fm_core.cc, fm_op_kernel.cc and sin.cc at f67d41d313b7dc85f6fb99e79e515cc9d208cfff. No global mutable state, allocations, external dependencies or unsafe code. Native 64-sample block interface accepts explicit phase increments and prepared gains; validated bounds (increment at most Nyquist, gain at most 8.0 Q24). The output is a fresh block, not accumulated into caller memory. Upstream scalar single-operator feedback is preserved; split multi-operator loops in algorithms 4 and 6 are still unsupported, as in the pinned source. Independent integer scalar model produced 32 three-block golden hashes and six sine reference samples. Tests check routing, silence, phase advancement and rejection without mutation. These are not measurements against a compiled upstream binary or full patch render. Envelope, key/velocity scaling, pitch and gain tables, voice allocation, sample-rate adaptation, cartridge and patch browser remain pending. The previous CI diagnostics endpoint continues to return 404, so this slice requires the full harness before acceptance.

## Prepared patch-to-voice slice

Adapted MSFA amplitude/pitch envelope stages, velocity/rate/key scaling tables, coarse/fine/fixed pitch and detune equations, Q24 gain and phase increment conversion, and the first prepared single-voice renderer from env.cc, pitchenv.cc, dx7note.cc, freqlut.cc and exp2.cc (same pinned revision and Apache notices). Normalized Q30 exponent table shared by a sample-rate-specific prepared Tables instance; frequency conversion uses integer division and Nyquist clamp rather than upstream rate-specific table rounding. Amplitude EG uses original 64-sample calibration; pitch EG compensates for sample rate. Apply patch transpose with bounded MIDI note, no LFO, AMS, pitch bend, oscillator sync/free-running phase, operator on/off, or host resampler yet. Release completion is not assumed silent for nonzero L4. Tests cover frequency/level calibration, bounded inputs, sustain/release and deterministic patch-driven mono rendering. Full upstream binary reference, actual runtime cartridge, polyphony, presets and performance validation remain outstanding.

Bounded polyphonic wrapper: sixteen inline voice slots sharing prepared sine/frequency tables, channel/key ownership, retrigger of the same held note, free/released/oldest-held priority, explicit all-notes-off and hard reset. Finished releases retire only below the scalar kernel threshold; nonzero release-level voices may persist until stolen. Native 64-sample block events only; abrupt stealing/retrigger is an acknowledged preview limitation, and the i64 sum leaves mix headroom to the host. A future adapter must provide sample-offset delivery or a documented native-block event latency and de-clicking; do not claim current sample accuracy or cartridge integration.

## FM modulation and audio-side adapter

Ported MSFA lfo.cc's six waveforms and two-stage delay, original pitch modulation formula, and original approximately ±3-semitone bend. LFO state is voice-local and initialized on note-on; this differs from the original global LFO, including free-running phase. Delay saturates and zero delay is immediate. AMS and oscillator key-sync/free-run parity are still outstanding. Pool maintains channel bend for future and active notes, and on replacement blends the last old output sample to the new voice during one native block; this reduces a replacement discontinuity without a second voice but is not a full old-tail crossfade. The new rove-audio/fm_instrument.rs adapter renders cached 64-sample blocks into arbitrary host partitions, offers smoothed gain/CV, note ownership and direct bend, and selects patches for future notes. Explicit native-block control latency 0–63 samples (at 48 kHz at most 1.313 ms); no claim of sample-accurate MIDI or physical device routing. The adapter is not yet registered in the trusted cartridge catalog, per the existing verification gate. Tests cover six waveforms, delay/bend, partition invariance and callback allocator activity. No native build or dependency additions. Both prior CI platforms failed; job diagnostics remain unavailable and local Cargo is absent.

## FM interchange and offline audition

Validated 163-byte single-voice SysEx and 4104-byte bulk-bank interchange, exact pack/unpack checks, standard operator mask handling, checksums and create-only export. `fm list INPUT.syx`, `fm extract INPUT.syx INDEX OUTPUT.syx`, and `fm audition INPUT.syx INDEX NOTE OUTPUT.wav` are explicit offline commands, zero-based indices, 3-second protected stereo PCM audition. The current library borrows a validated file; it is not a persistent indexed patch browser. The scalar MSFA upstream omits AMS, so the ROVE extension maps depth and operator sensitivity to bounded unipolar log2 attenuation (0, 1, 2 or 4 octaves of gain attenuation at maximum depth), controlled by the original LFO waveform and delay. This is intentionally not claimed as DX7-calibrated. Oscillator free-running sync parity, native browsing, stored patch identity and live registration remain open. No new dependency or policy changes. Regression tests cover lossless interchange, corrupt fields and offline CLI output. The 32 prior scalar reference fingerprints were independently recalculated and matched; this does not establish that Rust CI passes.

## FM editable patch catalog

Added stable operator/global field names, 145 numeric addresses, atomic validated edits and printable 10-byte rename. Packed operator index 0 means physical operator 6; algorithm, transpose and other values use the raw Yamaha encoding. Eight original ROVE parameter recipes provide starter material (not yet auditioned or acoustically accepted). Immutable FM store accepts validated single voices or banks, 512 files / at most 2,101,248 bytes, strict IDs, create-only atomic publication, FNV-1a identity (noncryptographic), deterministic case-insensitive name/ID search and algorithm metadata. Single trusted writer; no hostile concurrent-filesystem guarantee. Offline commands `fm library import/list/search/audition`, `fm factory list/export`, `fm edit` provide control-side access. No live engine registration, UI or patch overwrite. Test additions cover every field maximum, roundtrip, name validation, search and identity. CI remains blocked by inaccessible job logs and local Rust toolchain absence.

## sndkit timing and trigger utilities

Extended the existing MIT-noticed sndkit module using dsp/metro.org,
dsp/tdiv.org and dsp/thresh.org at upstream revision
f85a5437de51a6f142e4e0c637e7b28aa770c11a:

- Metro: immediate initial/reset impulse, normalized phase-wrap timing
  with f64 state, phase-preserving frequency changes, validated
  8–192 kHz sample rate and 0 or 1 microhertz through sample-rate
  frequency. Zero frequency emits only the initial impulse.
- TriggerDivider: integer phase/offset selection, atomic configuration,
  invalid division/offset rejection and deterministic reset. Sustained
  true inputs count on every sample, as in the source trigger algorithm.
  Shrinking below the current counter restarts the division.
- Threshold: rising/falling/either strict crossings, original -1
  initial sample, exact threshold equality does not trigger, rejection
  of nonfinite controls/inputs without state mutation.

The existing stmlib DcBlocker covers the same first-order DC removal
recurrence as sndkit dcblocker.org; retain that shared implementation
instead of adding a duplicate. All three new primitives have fixed
instance-local state and require no dependency or allocator. They are
DSP APIs, not yet registered cartridges or graph nodes.

Three Rust regression tests are authored. An independent Python model
checked 30 metronome rate/frequency cases over one second (within one
pulse and one sample of ideal timing) and 2080 division/offset pairs
against integer phase. These checks are not execution of the Rust
implementation or device performance measurements. Cargo is unavailable
in the current environment; exact-revision full harness remains open.

## Soundpipe trigger and sequencing primitives

Extended the existing MIT-noticed Soundpipe module using modules/tgate.c,
count.c, trand.c, switch.c and maygate.c from upstream revision
3efb43bdabd0ed23b17c694292b5a79f1692a3ea. The upstream root LICENSE
was inspected and matches the existing Paul Batchelor 2020 MIT notice.

- TimedGate: retriggerable integer-sample duration, zero duration
  cancels the gate. A duration change affects the next trigger only.
- TriggerCounter: looping or one-shot sequences, original -1 initial
  and -2 finished sentinels. Nonpositive lengths are rejected.
  Reconfiguration deliberately resets the sequence.
- TriggerRandom: held random value with validated finite bounds.
  Uses the existing instance-local stmlib LCG rather than the upstream
  shared RNG. Double-precision interpolation avoids f32 overflow.
- TriggerSwitch: toggles between two input signals; sanitizes the
  selected sample. Abrupt switching is intentional, not crossfaded.
- ProbabilityGate: pulse or held-output mode, deterministic local RNG,
  exact zero/one probability endpoints (strict less-than comparison
  with a half-open random interval, a deliberate upstream adaptation).

These APIs accept boolean discrete triggers: a held true input counts
or retriggers on every sample. No new dependencies, heap allocation,
native code or quality-policy change. Five unit regressions added.
Independent Python reference models passed 87,380 timed-gate event
sequences against absolute expiry, 384 counter cases against trigger
counts, and 100,000 finite extreme-range random interpolations.
A seeded 4096-draw probability model accepted 1048 draws at p=0.25.
These results do not compile or exercise the Rust implementation.
Rust tooling is unavailable in the current environment. Full harness,
runtime graph/cartridge exposure and device timing remain pending.

## DaisySP water-drop physical percussion

Added `rove-dsp/src/daisy/drip.rs`, a bounded adaptation of DaisySP
`Source/PhysicalModeling/drip.cpp` and `drip.h` at revision
2c72eaf9eac5fc0dca1919d65d606da907832618. The inspected header identifies
the MIT-licensed DaisySP/Soundpipe port and Perry Cook's original
water-drop model. The existing DaisySP module retains the full source
license notices.

Three independent complex resonators retain the stochastic excitation,
frequency jitter, upward frequency sweep, decaying system energy and
two-sample output difference of the source concept. Complex rotation
replaces the original time-varying direct-form resonators; frequency is
bounded to 0.24 cycles/sample, with the shared Plaits interpolated sine
table and per-instance stmlib RNG. Frequency, collision rate, excitation
duration, damping and sweep are validated when preparing the configuration.
Decay and sweep rates scale relative to 48 kHz. Accent is validated before
retriggering, which clears prior resonance; zero duration produces no
excitation. Tail resonance continues after the excitation duration.
Output is sanitized and clipped to unity; this is not sample parity or
a full DaisySP Drip port. Existing Plaits drums and waveguide engines
are retained rather than duplicated.

Independent double-precision Python model checks (using exact trigonometry
instead of the Rust lookup table): at 8, 44.1, 48, 96 and 192 kHz, a 600 Hz
root, 250 ms excitation, 100 collisions/s, damping 0.7, full sweep and
seed 7 produced peaks 0.107657, 0.079240, 0.050612, 0.088186 and 0.057167,
respectively. All five tails were below 1e-5 during the last 125 ms of a
one-second simulation. Another 24 extreme-parameter combinations across
three sample rates completed with finite bounded output. These results
are numerical model checks, not compiled Rust or audio listening evidence.
Two Rust regressions cover deterministic rendering, decay, invalid input,
zero duration and reset. No dependency or harness changes. Cargo is
unavailable in this environment; full harness, cartridge registration,
listening tests and device CPU/latency acceptance remain pending.

## sndkit formant and peaking filters

Added `rove-dsp/src/sndkit/filters.rs` with adaptations of
`dsp/vowel.org` and `dsp/peakeq.org` at revision
f85a5437de51a6f142e4e0c637e7b28aa770c11a, retaining the existing
MIT notice. Both use the shared stable, f64-state Biquad implementation
with coefficient preparation outside the sample loop.

- VowelFilter: five parallel formant bands with user-specified center
  frequency, nominal analog bandwidth and normalized linear peak gain.
  Parameter morphing prepares new shapes; it does not crossfade running
  state. Unlike upstream, this uses peak-normalized bandpasses and does
  not redistribute measured voice-part tables. No bundled vowel presets.
- peak_eq: dry/allpass blend algebraically folded into a single
  biquad, with linear gain 0–4 and frequency/bandwidth validation.
  Half-angle sine identity avoids rounding the low-frequency cosine
  to unity. This deliberately improves low-frequency numerical accuracy
  while reusing the existing Plaits sine lookup.

Independent JavaScript numerical checks loaded the actual 641-entry
repository sine table and emulated its f32 interpolation. Across 718
tested coefficient configurations at 8, 44.1, 48, 96 and 192 kHz, all
passed the strict second-order stability conditions. The initial EQ
sweep exposed a maximum absolute center-gain error of 2.97794; the
half-angle correction reduced it to 0.00003678. The formant center-gain
error was at most 4.55e-8, and neutral EQ was unity in the tested cases.
The independent time-domain model's 20 Hz / 192 kHz / gain 4 squared
amplitude error was 1.10e-8. These are reference-model checks, not Rust
execution. Four Rust regressions cover neutral EQ, gain response,
low-frequency precision, shape interpolation, decay and invalid inputs.
No new dependencies, heap allocation, harness changes or cartridge
registration. Full Rust compilation, formatting, Clippy, listening tests
and target timing remain unverified; no Cargo executable in this
environment.

## Vocal excitation and oral waveguide

Added `rove-dsp/src/sndkit/vocal.rs`. The oral tract adapts sndkit
`dsp/tract.org` at f85a5437de51a6f142e4e0c637e7b28aa770c11a
(Pink Trombone lineage). The glottal source is an independent polynomial
flow derivative, not a port of sndkit's Liljencrants-Fant implementation.
It provides pitch, open fraction, opening/closing skew, level and seeded
aspiration noise. The two polynomial lobes have equal continuous-time
area; sampled signals can have residual DC and aliasing, particularly
at high pitch. No bandlimited or LF-model parity is claimed.

The 44-section oral pressure waveguide uses positive validated diameters,
area-ratio scattering, glottal/lip reflection, per-step damping and two
propagation steps per host sample. Tract resonances scale with host rate;
there is no sample-rate-independent anatomical calibration. Geometry
replacement explicitly clears the wave history; continuous tongue
articulation requires a future transition design. No nasal branch,
turbulence, fricative generator or complete speech engine yet.
Output clipping bounds the returned sample but can distort extreme
geometry; the internal propagation is not clipped.

Independent JavaScript numerical models checked 16 open-fraction/skew
combinations using 100,000 integration points each: maximum absolute
pulse peak 0.99999999923 and mean residual 7.82e-10. Six tract impulse
geometries over 48,000 samples each had finite output and decaying tails,
including alternating 0.1/4.0 diameters and expanding/contracting tubes.
The uniform tube first responded at host sample index 21; its peak
was 0.119617. Extreme expanding geometry reached 3.177346 before
the output clamp, demonstrating why gain management is still needed.
These are mathematical model checks, not Rust or listening-test evidence.
Three Rust unit regressions added. No dependency or harness changes.
Cargo/rustc/rustfmt are absent in the current environment; full compiled
validation, audio quality, hardware timing and cartridge exposure remain
unverified.

## sndkit random modulation and true frequency modulation

Added `rove-dsp/src/sndkit/modulators.rs` with adaptations of
`dsp/rline.org` and `dsp/fmpair.org` at revision
f85a5437de51a6f142e4e0c637e7b28aa770c11a, retaining the existing
MIT notice.

- RandomLine: original wrapping 32-bit LCG, 24-bit phase accumulator,
  normalized linear interpolation between independent random endpoints.
  Rate is a prepared validated increment; sub-LSB rates quantize to
  zero. This output is unipolar; external modulation scaling is needed.
- Jitter: two independent random lines, one modulating the other's
  segment rate between ordered prepared bounds. Rejects reversed bounds
  without advancing either state.
- FmPair: true frequency modulation, unlike a phase-offset FM operator.
  Uses separately borrowed normalized periodic carrier and modulator
  tables (power-of-two lengths 2–65536). Linear interpolation wraps the
  last sample to the first; no allocation or guard sample. Recursive
  feedback is limited to ±0.75; modulation index is limited to 0–8.
  Signed instantaneous frequency is supported via explicit floor and
  modular arithmetic. No oversampling or bandlimiting; aliasing remains
  possible, especially with high pitches, indices or bright waveforms.
  Borrowed waveform storage must outlive the processor. This is not
  a replacement for the existing Plaits or MSFA FM implementations.

Independent JavaScript numerical models passed 65 signed phase-wrap
checks against mathematical modulo, 196608 seeded random-line samples,
32768 jitter samples and 331776 FM samples across 81 parameter
combinations. Maximum tested feedback magnitude was 3.961995
(the analytic bound is 4), and maximum output magnitude was 1.
Four Rust unit regressions added for endpoint interpolation,
reproducibility, invalid parameters, reverse frequency and bounded
feedback. The numerical results are not compiled Rust execution.
No new dependencies, heap allocation, harness policy changes, graph
registration or UI controls. Compiled harness, audio listening and
target timing remain unverified.

## Modulated delay, granular playback and ADAA effects

Added and exposed three modules in `rove-dsp`:

- `sndkit/delays.rs`: Chorus and ClockDelay are bounded adaptations of
  sndkit `dsp/chorus.org` and `dsp/vardelay.org` at revision
  f85a5437de51a6f142e4e0c637e7b28aa770c11a, retaining the MIT notice.
  Both reuse the shared causal DelayCursor. Chorus uses a sine lookup,
  linear interpolation and a prepared lowpass pole instead of the
  upstream magic-circle LFO and allpass interpolation. ClockDelay measures
  discrete pulse intervals, clamps targets to storage capacity, holds the
  last target during clock loss, and slews the read delay rather than
  immediately changing it. The original ROVE stereo MultiTap adds up to
  64 fixed feedforward integer-delay taps, normalized by tap count.
  Caller-owned initialized delay storage must remain consistent.
- `granular.rs`: original ROVE fixed-capacity sample grain pool, not a
  port of Clouds or Beads. Up to 64 grains play a borrowed mono loop with
  signed fractional playback increments, per-grain duration, level,
  stereo pan and triangle/parabolic/Hann windows. Exact zero window
  endpoints; full-pool spawns are rejected rather than stealing voices.
  Output is normalized by configured capacity. No capture, scheduler,
  stereo source, time-stretch analysis or bandlimited resampling.
- `nonlinear/adaa.rs`: original first-order antiderivative antialiasing
  implementation with hard clip, cubic soft clip and saturated full-wave
  rectifier. Analytic piecewise antiderivatives, midpoint fallback for
  tiny differences and aligned two-sample dry averaging. Fixed controls
  per instance. The dry path is therefore not a transparent unity
  bypass; crossfade or explicit bypass externally as needed. ADAA is
  not alias-free and its frequency response and audio quality still
  require spectral and listening tests.

Independent JavaScript numerical models passed 48 fractional-delay
impulse cases, 25 clock/ratio/slew configurations, 252 granular
configurations (22260 samples), 12003 numerical antiderivative checks
(maximum derivative error 5e-6), and 56307 bounded ADAA transitions.
The models are not compiled Rust execution and do not establish sonic
parity or target CPU performance. Nine Rust regression tests added.
No new dependencies, heap allocation in the new DSP cores, or harness
policy changes. The modules are exported by rove-dsp, but are not yet
registered in a runtime graph or exposed in cartridge UI. Cargo,
rustc and rustfmt are unavailable in the current environment; full
formatting, compilation, Clippy, harness and target acceptance remain
pending.

## Spectral processing foundation

Added and exported original ROVE modules `spectral.rs`,
`spectral/stft.rs` and `spectral/effects.rs`. No new dependencies or
third-party FFT implementation.

- Complex radix-2 in-place FFT/IFFT, 2–4096 power-of-two points,
  forward unnormalized and inverse scaled by 1/N. Real analysis and
  conjugate symmetry utilities. Taylor stage twiddles and complex
  recurrence avoid platform math. Invalid input is rejected before
  modification; large forward outputs can exceed the allowed inverse
  input domain, so arbitrary extreme-amplitude round trips are not
  guaranteed.
- Fixed-size half-overlap real STFT, 16–4096 points, sine analysis and
  synthesis windows. Identity reconstruction has N/2 samples latency.
  Positive-frequency editing callback, real-output reconstruction
  and reset. The host must budget synchronous per-hop FFT bursts and
  preallocate the state off the real-time stack. Arrays occupy about
  36 bytes per FFT point plus padding; no heap allocation in the core.
- Spectral gate with raw FFT magnitude threshold and attenuation.
- Complex spectrum crossfade, including possible phase cancellation.
- Magnitude freeze with live phase and captured-phase fallback for
  near-silent bins. No autonomous phase propagation or phase-vocoder
  time stretching. Extreme magnitudes are component-limited.

Independent JavaScript numerical models passed all 12 power-of-two
FFT sizes, direct DFT comparisons through 128 points, 49056 overlap-add
samples and 2944 magnitude calculations. Maximum FFT round-trip error
1.17e-13, relative Parseval error 4.29e-14, direct DFT error 8.28e-13,
identity overlap-add sample error 6.70e-15, window complement error
1.12e-15 and relative magnitude error 4.45e-16. Eight Rust regression
tests added. These reference checks are not compiled Rust execution.
Cargo/rustc/rustfmt are unavailable in the current environment.
Full formatting, compilation, Clippy, harness, callback scheduling,
device CPU/latency measurements, listening tests and cartridge/UI
registration remain unverified. No harness rules were changed.

## Spectral texture, autonomous freeze and convolution

Added and exported original ROVE modules `spectral/texture.rs` and
`spectral/convolution.rs`.

- Three-bin magnitude blur: weighted neighboring magnitudes with
  original nonzero-bin phase and neighboring-phase fallback for silent
  bins. DC/Nyquist are constrained to real values when processing is
  active, so edge magnitude is not necessarily preserved.
- PhaseFreeze: captures two adjacent real-analysis spectra, computes
  normalized complex phase ratios, and advances the newer captured
  phase on each render while retaining captured magnitude. Silent bins
  use a stationary phase fallback; no unwrapping, transient detection,
  phase locking or variable-hop resynthesis. Capture and playback must
  use the same FFT size and hop. This supports autonomous frozen
  textures but is not a complete phase vocoder or time stretcher.
- SpectralDelay: caller-owned frame ring with up to 256 frames and
  independent delay for each positive-frequency bin. Complex feedback
  is bounded to ±0.95 and components are bounded. Abrupt delay changes
  can cause phase discontinuities; delay is measured in STFT hops.
- Convolver: unpartitioned FFT overlap-add linear convolution,
  power-of-two sizes 16–4096, half-size input blocks, impulse response
  up to N/2+1 coefficients (2049 maximum). Prepares the kernel once.
  No implicit IR normalization or output clipping. Long reverb IRs
  require partitioned convolution and runtime scheduling; this is a
  short-IR foundation rather than a full convolution reverb.

Independent JavaScript numerical models compared 27 convolution
configurations (73584 output samples) against direct FIR, including
block boundaries and zero-input tails. Maximum absolute error
5.96e-8 with f32 output rounding. Across 28 phase configurations
(458752 phase steps), maximum unit-phase component error was
3.42e-12 and maximum unit-magnitude error 2.23e-16. Twenty spectral
delay configurations (102400 bin samples) matched analytic impulse
echoes within 1.67e-16. Twenty blur configurations matched interior
bin magnitude targets within 8.89e-16. Six Rust unit regressions added.
These are independent reference-model checks, not Rust execution or
audio listening results. No dependencies or harness policy changes.
Compiled harness, runtime integration, target performance and audio
quality remain unverified.

## Partitioned convolution, cross-synthesis and phase analysis

Added and exported original ROVE modules `spectral/partitioned.rs`,
`spectral/cross.rs` and `spectral/phase.rs`.

- Uniform partitioned convolution with 16–4096-point FFTs and up to
  256 partitions. The maximum supported IR length is 524288 samples
  (10.92 seconds at 48 kHz), not a demonstrated real-time limit.
  Caller-owned kernel and history buffers each hold P*N complex f64
  pairs; maximum storage is 32 MiB for those two buffers together.
  Fixed half-FFT hop, frequency-domain delay line, prepared kernels,
  linear overlap-add, no implicit gain normalization or output clipping.
  CPU cost scales with the number of partitions; host scheduling,
  nonuniform partitions and stereo processing remain future work.
- CrossSynthesis: box-smoothed modulator magnitude envelope applied
  to carrier magnitude, preserving carrier phase and relative fine
  structure. O(B) sliding envelope, radius up to 64 bins, bounded gain
  compensation. Both frames must have matching FFT normalization.
  Silent carrier bins cannot be excited by the modulator alone;
  DC/Nyquist are constrained to real values during active processing.
  This is a spectral vocoder building block, not a complete voice effect.
- SpectralDynamics: independent linear-magnitude per-bin compression,
  attack/release smoothing in frame units and phase preservation.
  The ratio is not a dB-domain compression slope; no stereo linking.
- PhaseTracker: fixed-hop inter-frame phase residual estimates
  instantaneous frequency in FFT-bin units. Range-reduced arctangent
  and prepared expected phase rotations require no math dependency.
  First-frame, silent, DC and Nyquist bins return nominal frequency
  with reliable=false. Other estimates are ambiguous by integer
  multiples of FFT_size/hop; the reliable flag only indicates
  non-silent adjacent frames. No complete phase-vocoder synthesis,
  variable-hop time stretching, phase locking or pitch shifting yet.

Independent JavaScript numerical models passed 26 partitioned
convolution configurations (30480 output samples, including 256
partitions and ring wrap), maximum absolute direct-FIR comparison
error 5.93e-8 with f32 output rounding. Principal-angle checks:
16384 points, maximum wrapped error 1.34e-15 radians. Off-bin
frequency estimation: 240 configurations, 30720 phase steps,
maximum absolute error 2.33e-11 bins. Sliding-envelope checks:
18 configurations, maximum absolute error 1.25e-14. Dynamics:
80 configurations, maximum gain smoothing error 6.11e-16 against
the closed form. Eight Rust regressions added. These are numerical
reference checks, not compiled Rust or audio listening evidence.
No new dependencies, heap allocation in the processing cores or
harness policy changes. Compiled harness, formatting, Clippy,
runtime graph registration and target performance remain unverified.

## Fixed-hop phase vocoder, spectral flux and harmonic masking

Added and exported original ROVE modules `spectral/vocoder.rs` and
`spectral/transient.rs`. Shared phase rotation, argument and magnitude
helpers have module-scoped visibility instead of duplication.

- Vocoder: 16–4096-point FFT, separate fixed integer analysis and
  synthesis hops in 1..=N/2, instantaneous-frequency phase propagation
  and normalized weighted overlap-add. Duration ratio is synthesis
  hop / analysis hop. Unity-ratio processing preserves original phases
  and reconstructs input with N-analysis_hop samples of delay. Host
  supplies complete input hops, accepts variable-sized output hops,
  handles initial/final zero-padding and schedules FFT work. Optional
  explicit phase reset at a transient; no automatic detector connection,
  phase locking, formant preservation, or pitch-resampling stage.
  Unequal-hop startup/flush and transient resets may cause amplitude
  or phase artifacts. Output is finite-sanitized, not gain-limited.
- FluxDetector: half-wave spectral magnitude change normalized by
  current magnitude sum, adaptive baseline and sensitivity, minimum
  threshold and frame-counted holdoff. First frame and falling levels
  alone do not trigger. Not a complete beat tracker.
- harmonic_mask: triangular spectral gain around positive harmonics
  of an externally supplied fractional fundamental, adjustable
  half-width and mix; no automatic pitch detection or source separation.

Independent JavaScript numerical models passed 15 unity-hop
configurations (90186 output samples, maximum absolute reconstruction
error 2.18e-13), including non-divisor hops and FFT sizes up to 4096.
Nine unequal-hop off-bin sinusoid cases covered compression and
expansion (duration ratios 0.5, 1.5 and approximately 1.67), with
maximum steady-state relative frequency error 2.81e-5 using
zero-crossing estimates. This is a narrow tonal test, not evidence
of artifact-free time stretching on music. Twelve flux/holdoff
configurations passed; 36 harmonic mask configurations (6660 bins)
matched a brute-force nearest-harmonic reference exactly.
Five Rust unit regressions added. No new dependencies, allocator
requirements or harness changes. Cargo/rustc/rustfmt are unavailable
in the current environment. Compiled harness, UI/runtime integration,
transient listening tests, independent pitch shifting and device
performance remain outstanding.

## Rational resampling, stereo imaging and transient shaping

Added and exported original ROVE modules `resample.rs`, `stereo.rs`
and `dynamics/transient.rs`.

- SincTable: prepared 32-tap Blackman-windowed sinc filter, 129 phase
  rows and linear phase-table interpolation. Rates 8–192 kHz, with
  conversion ratios limited to 1:4 through 4:1. Integer-rational
  positioning ensures independent output chunks agree, and downsampling
  lowers the cutoff. Finite borrowed source, zero-padded boundaries,
  no streaming FIFO. No unity-rate bypass; even equal-rate conversion
  has a lowpass response. Output can overshoot and requires headroom.
  This is the resampling stage for eventual independent pitch shifting,
  not a fully connected pitch-shift effect.
- Width: smoothed mid-side width in 0–2 with unchanged mono sum.
- Decorrelator: opposite-polarity delayed mid added to the side signal,
  preserving the mono sum up to output rounding; not binaural audio.
- Crossfeed: symmetric one-pole filtered opposite-channel headphone
  crossfeed, not HRTF processing. No localization claim.
- TransientShaper: linked stereo rectified fast/slow envelope
  followers with separate signed onset/body gain, bounded common gain
  in 0–2. Sample-domain heuristic, not a compressor or true-peak limiter.

Independent JavaScript numerical models passed ten conversion
ratios, 1290 phase-row DC normalization checks (maximum error
1.12e-15), exact chunk independence, low-frequency sinusoidal
gain error at most 0.000372 and worst tested input-Nyquist
stopband peak 0.000383 on downsampling. These are isolated tone
checks, not a full passband/stopband characterization. Mid-side
mono compatibility checked 20480 frames (maximum sum error
1.50e-7); crossfeed symmetry and bounds checked 49152 frames;
81 transient control combinations maintained gain bounds.
Eight Rust regression tests added, including decorrelation
impulse and stereo linking. No new dependencies or harness policy
changes. Rust toolchain remains unavailable in the current
environment, and numerical models are not compiled validation.
Full harness, frequency-response sweeps, listening tests, streaming
pitch-shift composition, runtime and cartridge registration remain
outstanding.

## Three-band dynamics, diffusion and spring-inspired reverb

Added and exported original ROVE modules `dynamics/multiband.rs`
and `reverb/diffusion.rs`.

- Complementary three-band crossover: two parallel first-order
  lowpass filters and difference bands, low/mid/high summing to
  the sanitized original signal. Prepared coefficients, shallow
  overlapping bands; not a fourth-order Linkwitz-Riley crossover.
- Multiband: independent stereo-linked peak detection, compression,
  attack/release smoothing and makeup gain for the three bands.
  Compression ratios are linear-amplitude ratios, not dB slopes.
  Output is not clipped and makeup gain requires headroom.
- Diffuser: four serial integer-delay allpass stages with static
  coefficients and caller-owned buffers. Near-unity impulse
  energy; useful as a reverb input diffuser.
- Spring: feedback echo with lowpass damping and three first-order
  dispersive allpass stages. Bounded static feedback and prepared
  controls; no measured spring impulse response, calibrated spring
  dispersion or full modal model. This is a spring-inspired effect.

Independent JavaScript numerical models passed 15 crossover
configurations (122880 stereo frames, zero f32 reconstruction
error in these cases), 48 dynamics configurations (maximum
gain error 5.56e-15 versus closed form), nine diffusion impulse
configurations (maximum energy deviation 4.78e-8), and 144
spring feedback configurations (65536 samples each, worst peak
in final 5536 samples 2.75e-9). Five Rust regressions added.
These are independent reference-model results, not compiled
Rust or listening evidence. No additional dependencies or
harness policy changes. Local Rust tools remain unavailable;
the connector does not expose a workflow dispatch operation.
Full harness, CPU profiling, runtime registration and cartridge
integration remain outstanding. Plate and shimmer reverbs remain
future work.

## Lookahead limiting and plate-inspired reverberation

Added and exported original ROVE modules `dynamics/lookahead.rs`
and `reverb/plate.rs`.

- Lookahead: stereo-linked sample-peak limiter with a fixed N-sample
  audio delay, 1..8192 samples, and a monotonic sliding peak queue.
  Instantaneous gain reduction and smoothed gain recovery. The
  queue is amortized O(1), with worst-case O(N) work for one sample.
  The output ceiling applies to discrete samples, not intersample
  peaks. This is not a true-peak or mastering-grade limiter.
- Plate: four-stage allpass input diffusion feeding an eight-line
  orthogonal Hadamard feedback delay network, with lowpass damping,
  mono excitation, decorrelated stereo wet outputs and wet/dry mix.
  Caller-owned buffers and static coefficients. This is an original
  plate-inspired algorithm, not a physical or measured plate model.
  Delay lengths and decay calibration, modulation, listening tests
  and target profiling remain host responsibilities.

Independent JavaScript numerical models passed 112 limiter
configurations (340608 stereo-frame steps), including an 8192-entry
queue, rising/falling peaks, repeated impulses and release changes.
The queue peak and gain matched a direct sliding-window reference
exactly in these cases. Orthogonal matrix energy was checked on
4096 vectors (maximum absolute error 3.56e-15). Twenty-four plate
impulse configurations (1572864 samples) remained finite and decayed;
worst peak in the final 5536 samples was 2.47e-7.
Four Rust unit regressions added. No additional dependencies,
heap allocation in either processing core or harness policy changes.
The Rust toolchain is unavailable in the present container, and
the connected GitHub tools do not expose workflow dispatch.
Numerical models are not compiled Rust validation. The full harness,
real-time scheduling, listening tests and cartridge integration
remain outstanding. Shimmer and composed pitch shifting remain
future work.

## Creative real-time pitch shifting and feedforward shimmer

Added and exported original ROVE modules `pitch_shift.rs` and
`reverb/shimmer.rs`.

- PitchShift: two linearly interpolated read heads sharing one
  borrowed 16..8192-sample delay buffer. Fixed pitch ratio 0.5..2,
  complementary triangular windows, phase wrapping at zero head
  weight and exact fixed-delay behavior at unity ratio. Input is
  normalized and output remains bounded by the interpolation and
  crossfade. The read sweep produces modulation sidebands and
  combing for some inputs; linear interpolation is not bandlimited.
  No transparent music pitch-shift or formant preservation claim.
- Shimmer: combines a fully wet plate-inspired reverb and an upward
  pitch-shifted mono version of its tail, with prepared intensity
  and wet/dry controls. Feedforward, not octave-shifted feedback;
  no regenerative shimmer or phase alignment between tail paths.

Independent JavaScript numerical models passed 30 pitch
configurations (348720 sample steps), with exact steady-state
DC reconstruction and bounded output. Fifteen specially aligned
sinusoidal cases also showed the expected shifted tone; these
do not establish broadband pitch-shift quality. Fifty-four
shimmer impulse configurations (884736 samples) remained finite
and decayed, with maximum late-tail magnitude 2.46e-11.
Three Rust unit regressions added. No additional dependencies
or harness policy changes. Local Rust tools remain unavailable;
no Rust workflow result was found. The reported Vercel deployment
status is unrelated to DSP validation. Compiled harness, audio
quality, CPU profiling, runtime and cartridge integration remain
outstanding. Prioritize a compiled validation pass before further
large-scale expansion.

## Gate, expansion, harmonic excitation and integration inventory

Added and exported original ROVE modules `dynamics/gate.rs` and
`nonlinear/exciter.rs`.

- Gate: independent sidechain amplitude, open/close hysteresis,
  sample-counted hold, configurable closed floor and smoothed
  stereo-linked opening/closing gain.
- Expander: downward linear-domain expansion with a bounded gain
  ramp below threshold, strength, floor and attack/release.
  Not a calibrated dB-ratio expander.
- MultibandExpander: three overlapping complementary crossover
  bands, independently prepared expansion and linked stereo gain.
- Exciter: high-band quadratic/cubic nonlinear residual with
  tracked DC removal and parallel mixing; independent stereo
  wrapper available. Not oversampled or peak-limited. Additional
  harmonics may alias; gain staging and listening tests required.

Independent JavaScript numerical models checked 45 gate control
configurations (92160 steps), 65 hold durations, 108 expansion
configurations, 36864 complementary crossover frames, and 81
exciter configurations. Neutral expansion gain and f32 crossover
reconstruction errors were zero in the tested cases; the largest
late constant-input exciter error was 3.38e-6 and observed peak
output was 1.139. Five Rust regression tests added, not executed.
No new dependencies or harness changes.

The new `migration/recent-dsp-integration.tsv` inventories 54
recent DSP additions in six categories, with stable descriptive IDs,
subcategory, Rust source module and public symbol, processing
granularity, and storage classification. All 54 source declarations
were located across 30 files by text inspection. Storage classes
are preliminary integration hints: none means no separate large
storage requirement, not stateless; inline means substantial
embedded storage or prepared tables; borrowed means external
buffers or source/target slices are involved. The manifest is not
a complete inventory of all historical DSP and is NOT an executable
registry, parameter schema or runtime qualification. Every entry
is explicitly unqualified. Existing architecture boundaries and
trusted registration rules remain intact.

The owner's Mac validation is pending. Group future work into
coherent batches, preserve isolated simulator testing, and do not
promote entries until the compiled harness and appropriate runtime,
resource and sonic checks pass. No claim of background work or
compiled validation is made.

## Rhythm, multimode filtering, comb and additive synthesis

Added and exported `sndkit/euclid.rs`, `filter/morph.rs` and
`oscillator/additive.rs`.

- Euclid and Pattern adapt the simple bucket-based bitmask algorithm
  from sndkit dsp/euclid.org at f85a5437de51a6f142e4e0c637e7b28aa770c11a,
  retaining the MIT notice. Supports 1–32 steps, zero through all
  pulses, positive rotation, and trigger-driven sequencing. This is
  the simple accumulator variant, not the recursive Bjorklund port.
  Rotation is explicit; patterns do not necessarily start with a hit.
- MorphFilter: lowpass, damping-scaled bandpass, highpass blending
  through the existing state-variable filter. Not constant loudness;
  rapid retuning needs smoothing and audible testing.
- Comb: caller-owned integer delay with independent feedforward and
  stable fixed feedback. Output is not normalized or peak-limited.
- Additive: 1–64 signed harmonic amplitudes with shared fundamental
  phase, normalized sum and partial fade between 0.4 and 0.49
  cycles/sample. Uses existing sine lookup. No claim of alias-free
  rapid modulation; table approximation and CPU costs need profiling.

Independent JavaScript numerical models checked 11968 Euclidean
patterns (290224 step comparisons) against floor-difference
references; 100 comb configurations (409600 samples) against
geometric impulse responses, maximum absolute error 1.43e-7;
100 multimode impulse configurations remained finite; 72 additive
configurations (294912 samples) remained bounded using ideal sine.
Seven Rust unit regressions added but not executed. The integration
inventory now has 58 entries, all unqualified. The four added public
symbols were located by text inspection. No dependencies or harness
policy changes. The owner's Mac validation remains pending; these
reference checks do not substitute for Rust compilation, full
harness, listening tests or runtime qualification.

## Coupled waveguide and struck/collision percussion

Added original ROVE modules `physical_excitation/coupled.rs`,
`physical_excitation/shaker.rs` and `modal/struck.rs`. Reuse
the existing bow friction approximation, delay cursor, modal
bank, state-variable filter and deterministic random generator.

- BowedString: a causal, single-round-trip delay with friction
  driven by relative bow speed and a normalized velocity proxy.
  Pressure, reflection loss and damping; bounded write amplitude.
  Not a two-directional string solver, and sustained periodic
  oscillation, pitch calibration and bow-position behavior are
  not established.
- ReedPipe: negative reflection and a closing-reed pressure-flow
  approximation with breath, stiffness and externally supplied
  noise. The half-round-trip-clock fundamental is nominal;
  musical self-oscillation and tuning require further validation.
- StruckBody: reusable modal percussion voice with membrane-
  inspired and metal-bar-inspired inharmonic mode layouts,
  brightness and Q controls, high-partial omission, additive
  retriggering and separate modal group outputs. Uses approximate
  frequency ratios and existing modal filter tuning. No calibrated
  membrane or bar geometry, nor measured impulse response.
- Shaker: seeded stochastic collision impulses into an SVF body,
  with bounded additive excitation energy and adjustable expected
  event rate and decay. Not a particle trajectory simulation.

Independent JavaScript numerical models checked 108 bowed-string
and 108 reed-pipe configurations (3538944 sample steps each);
both remained finite and within unity. High-reflection and
long-delay settings retained significant late energy within the
32768-sample observation window, so short release is not claimed.
72 modal configurations (2359296 samples) remained finite and
produced nonzero strikes; low-frequency high-Q cases retained
long tails. 54 shaker configurations (3538944 steps) were bounded
and deterministic, with zero late-tail output in the tested cases.
These are model checks, not Rust execution or evidence of acoustic
realism. Six Rust regressions added. All four public source
declarations located and entered in the 62-entry unqualified
integration inventory. No new dependencies or harness changes.
The owner's isolated Mac validation is pending; no local Rust
toolchain was found. Runtime registration and sonic qualification
remain gated on compiled validation.

## Live capture, granular scheduling and crossfaded loops

Added original ROVE modules `granular/live.rs`, `granular/cloud.rs`
and `granular/loop_player.rs`, exported through the existing granular
module.

- Capture: caller-owned rolling mono sample buffer, valid-history
  tracking, fractional age reads, chronological snapshot, and
  constant-time logical reset. Snapshot copying belongs outside
  the audio callback.
- LivePool: up to 64 fixed grain slots reading captured history
  before the current input is recorded. Freeze stops recording;
  grain positions advance relative to the moving capture head.
  Invalid/overwritten positions retire voices, which can click;
  no edge fade or lookahead guard for those cases yet.
- Cloud: regular or seeded Bernoulli event timing, manual triggers,
  position scatter, signed playback rate, existing grain windows,
  and saturating dropped-event accounting. Full pools reject new
  events rather than steal active grains. Immutable mono source.
- LoopPlayer: forward fractional playback of a borrowed selected
  mono region, optional overlapping seam crossfade. Loop period
  is shortened by the overlap; not pitch-preserving, reverse
  crossfaded, or bandlimited resampling. No automatic loop search.

Independent JavaScript numerical models checked five capture
capacities (30720 fractional read comparisons, maximum absolute
error 2.99e-8), 64 regular scheduler/capacity configurations
(262144 steps), 42 live age-motion configurations (21504 steps),
and 42 loop configurations (172032 steps). Loop phase matched
the direct modular reference for the tested binary-fraction rates;
maximum near-seam difference was 3.27e-9 in the floating-point
model. Seven Rust regressions added but not executed, including
seeded random scheduling and frozen capture tests. These models
do not establish compiled correctness or sonic quality. All four
public declarations were located and added to the 66-entry
unqualified integration inventory. No new dependencies, runtime
registration or harness changes. Mac compiled validation remains
pending. Stereo capture, streaming IO, boundary de-clicking,
bandlimited variable-speed playback, and host-level routing and
audition remain future work.

## Soundpipe triggered envelopes and sequencer utilities

Adapted four Soundpipe units from the pinned revision
3efb43bdabd0ed23b17c694292b5a79f1692a3ea, retaining the upstream
MIT copyright notice in both new source files.

- Ahr (modules/tenv.c): finite sample-counted linear attack,
  hold and release; retrigger starts from the current level.
  Checked total duration and defined zero-length stages avoid
  division by zero. Not bit-exact upstream accumulation.
- ExponentialAhr (modules/tenvx.c): triggered rising phase
  for a specified sample count, then exponential decay.
  Prepared update fractions replace callback exponentiation;
  starts silent, retriggers from current level, and clears
  near-zero state.
- TableSequence (modules/tseq.c): borrowed finite table,
  sequential wrap or seeded random selection with replacement,
  held output between triggers. Uses instance-local stmlib RNG
  rather than Soundpipe global RNG; shuffle is not a permutation.
- Increment (modules/incr.c): signed trigger step with finite
  validated bounds and initial value; f64 intermediate state
  avoids overflow for finite f32 endpoints. Invalid triggers hold.

Independent JavaScript numerical models checked 2601 linear
envelope configurations (59823 steps; maximum absolute error
1.12e-16), 80 exponential envelope configurations (327680 steps;
maximum absolute error 9.97e-13 against the closed form),
18 table sequencer configurations (73728 steps, integer-reference
LCG agreement) and 16 increment configurations (65536 steps).
Six Rust unit regressions added but not executed. The four
source declarations were located and added to the 70-entry
unqualified integration inventory. No new dependencies, runtime
registration or harness policy changes. Compiled Mac validation,
audio tests and runtime qualification remain outstanding.

## DaisySP modulated delay, phaser and resonant particles

Four bounded adaptations of DaisySP at pinned revision
2c72eaf9eac5fc0dca1919d65d606da907832618, with upstream MIT
notices retained. Particle additionally retains the Plaits notice.

- Flanger (Source/Effects/flanger.cpp): triangle-modulated
  fractional feedback delay with caller-owned storage, depth,
  rate, signed feedback, and adjustable wet/dry mix. Negative
  feedback and variable mix are ROVE extensions. At high feedback
  substantial gain is possible; downstream gain staging is required.
- StereoChorus (Source/Effects/chorus.cpp): two independently
  prepared modulated delay engines, mono excitation, linear pan
  and half-scale stereo summing. The existing mono sndkit chorus
  remains available. No claimed sample parity.
- Phaser (Source/Effects/phaser.cpp): single swept allpass delay
  with triangle LFO, smoothed integer delay target, bounded
  feedback excitation and write saturation. Does not reproduce
  the parallel multi-engine wrapper; changing integer taps can
  cause audible artifacts.
- Particle (Source/Noise/particle.cpp): sparse random impulses
  into a prepared 17-entry resonant frequency bank. Density,
  spread, gain, event-clocked retuning and explicit synchronization.
  Uses local RNG, resets filter state on retune, omits the original
  density-dependent gain compensation and limits output. Not an
  exact Plaits or DaisySP particle engine.

Independent JavaScript numerical models checked 108 flanger
configurations (884736 samples), 16384 stereo mixing comparisons,
81 phaser configurations (663552 samples), and 81 particle
configurations (663552 samples using ideal tangent rather than
the Rust approximation). The static phaser impulse energy
was 0.999999948. Flanger output was finite but reached 8.279
in the tested high-feedback cases: unity output is NOT guaranteed.
Particle noise was deterministic and zero density was silent.
Six Rust unit regressions added but not executed. Four public
declarations located and entered in the 74-entry unqualified
integration inventory. No new dependencies, runtime registration,
or harness changes. Compiled validation and listening tests
remain pending. DaisySP OnePole was not duplicated because
the existing stmlib port implements the same recurrence.

## sndkit quantized glide, exponential mapping and floating wavetable

Three bounded adaptations of sndkit at pinned revision
f85a5437de51a6f142e4e0c637e7b28aa770c11a, retaining the existing
MIT notice.

- QuantizedGlide (dsp/qgliss.org): borrowed finite table, normalized
  input and rising phasor, phase-wrap-latched target and cubic glide.
  Defined zero and unity glide settings. At unity glide the previous
  target is held until the next wrap. Phase decreases are treated as
  wraps; reverse phasors and abrupt phase resets are not distinguished.
- ExponentialMap (dsp/expmap.org): 257-point prepared lookup table
  for slopes -8..8, with the zero-slope linear limit and direct
  exp-minus-one series. No exponentiation in the sample path.
- FloatingOscillator (dsp/oscf.org): arbitrary-length borrowed
  periodic table (2..65536 samples), signed phase increment,
  fractional linear interpolation, reset and validated controls.
  Unlike the existing fixed-point power-of-two table oscillator,
  supports non-power-of-two waveforms; not bandlimited.

Independent JavaScript numerical models checked 161 exponential
mapping slopes (659617 samples; maximum absolute mapping error
0.000120221, monotonic in the tested cases), 60 glide configurations
(26560 steps; maximum blend error 3.34e-16), and 90 oscillator
configurations (368640 steps, exact phase agreement for the tested
binary-fraction increments and bounded sample values).
Four Rust regressions added but not executed. The three public
declarations were located and added to the 77-entry unqualified
integration inventory. No new dependencies, runtime registration
or harness changes. Compiled validation and listening tests remain
pending. Phazerville remains a candidate for separate source-level
licensing and compatibility review; no Phazerville code was added
in this batch.

## Kastle 2 sequencing, pattern generation and swing

Three bounded hardware-independent adaptations of Bastl Instruments
Kastle 2, pinned revision a4a7a0451038bc4ed4719f46573c3eff92e7c7ce.
Source files code/src/common/dsp/utility/Sequencer.cpp,
Sequencer.hpp and TriggerGenerator.hpp were reviewed; all carry
the MIT notice of Vaclav Mach (Bastl Instruments), copyright 2024.
That notice is retained in both new Rust source files.

- Pattern: 2–64 step bitmask, end-aligned power-of-two divider,
  evenly spaced exact pulse counts, repeated 16-bit MSB-first
  pattern input and seeded probability-based pattern generation
  with optional minimum one hit. Internally bit zero is step zero.
  Explicit lengths, pulses and exponents replace Q15 pot mappings.
- Sequencer: mutable trigger and CV bit patterns with independent
  keep, invert and random feed modes. Advance then mutate; CV
  combines taps at offsets 0, 3 and 5 using the upstream eight-value
  map, normalized by 1023. Next-step CV preview does not predict
  future feed mutation. Reset retains pattern and RNG.
- Swing: straight/swing/humanize modes with the upstream central
  pot dead zone, current-step parity, repeating humanize table,
  and one replaceable pending event. Host clock tick countdown
  and explicit cancellation, no hardware timer or PWM integration.

Independent JavaScript numerical models checked 2142 spaced
patterns, 441 divider patterns, 378 repeated patterns, 504
random patterns, 258048 CV tap comparisons and 864 swing timing
configurations (17988 countdown steps). Five Rust regressions
added but not executed. All three public source declarations
located and added to the 80-entry unqualified integration
inventory. No dependencies, runtime registration or harness
policy changes. These are bounded adaptations, not exact
firmware ports or claims of sonic parity. No hardware graphics,
sample content or product branding was incorporated.
Phazerville revision 7024f9d8b0647d18e93b62495781c020f0d16d7a
and Plinky revision ee4a340fe66fd2705299b4c15381acec44008f42
were identified for subsequent file-level review; no code from
either was incorporated here. Compiled validation and host
integration remain outstanding.

## Kastle Rungler and Plinky sequencing utilities

Added three bounded hardware-independent adaptations.

- Rungler: Bastl Kastle 2 KastleRungler.cpp/.hpp, revision
  a4a7a0451038bc4ed4719f46573c3eff92e7c7ce, retaining the 2024
  Vaclav Mach (Bastl Instruments) MIT notice. Eight-bit rotating
  register, same/invert/random feedback and original three-tap
  voltage map normalized by 255. Explicit seed and initial register;
  reset restores both, and realign retains mutations. These reset
  semantics differ from the upstream fake reset.
- Traversal and RandomArp: adapted Plinky sw/Core/Src/arp.h,
  revision ee4a340fe66fd2705299b4c15381acec44008f42. Repository
  LICENSE.md states that software excluding identified third-party
  elements is MIT-licensed. Reviewed arp.h and the repository notice;
  retained attribution and MIT terms. No graphics, sample assets,
  hardware or third-party library code copied. Traversal uses relative
  loop indices to support loops crossing the 64-step bank boundary,
  forward/backward, ping-pong, repeated endpoints, pause and
  random-without-replacement. RandomArp selects from eight held slots
  without replacement until each eligible slot has been played;
  host supplies note mapping, octave range, clock and gates.
  These are not full Plinky firmware or synthesis engine ports.
  Attribution completeness remains a release review item.

Independent JavaScript numerical models checked 256 register
states (4096 steps), 16384 directional traversal configurations
(1581184 steps), 512 random step bags (16640 selections), and
2040 arpeggiator bags (8192 selections covering all 255 nonempty
held-note masks). Five Rust regression tests added but not executed.
All three declarations located and added to the 83-entry unqualified
integration inventory. No new dependencies, runtime registration or
harness policy changes. Local toolchain availability was rechecked:
cargo, rustc and rustfmt are not installed; the Rust distribution
host could not be resolved. Mac compiled validation remains the next
qualification gate. Phazerville source search did not return usable
candidate files; no Phazerville code was added.

## Bulk qualification diagnostics

Added `tools/dsp_validation.py` outside the protected harness.
Run from the rove-next workspace:

    python3 tools/dsp_validation.py 2>&1 | tee "$HOME/Desktop/rove-dsp-validation.log"

The diagnostic runner checks the recent DSP inventory's structure,
unique IDs, classification values, unqualified status, public module
paths and public declarations. It loads the protected check.py task
lists unchanged and executes every task separately, recording each
exit status even if a preceding task fails. Missing executables
are reported instead of terminating the entire collection. The
runner returns nonzero on any failed diagnostic. An optional
--inventory-only flag performs source checks only. Neither mode
replaces the full shared gate or authorizes runtime promotion.
The script does not change sources or protected rules.

Independent source inspection of commit d6562ac found all 83
unique inventory declarations and their public module paths across
58 module files plus lib.rs; no invalid classifications or promoted
entries found. This was a connector-side inspection, not execution
of the new Python runner against a local checkout.

Removed unnecessary by-value array iteration over STFT history and
window in spectral/stft.rs, borrowing both arrays instead. At N=4096
this avoids expressing 49152 bytes of array copies per hop in the
source; actual generated-code and performance effects require profiling.
No change to the window, frame math or processing contract.

GitHub Actions quality run 49778523917 at 9fa7ca5 and run
49779963223 at d6562ac report failure on both macOS and Ubuntu.
The connector returned unavailable logs (BlobNotFound); the earlier
run had no artifacts. Root cause is not established. Local cargo,
rustc and rustfmt are absent and static.rust-lang.org cannot resolve.
Do not count these builds as passing. Owner Mac diagnostic output
is needed if CI diagnostics remain inaccessible. No new processors,
dependencies, runtime registrations or protected harness changes in
this qualification-focused batch.

### Native effect adapter batch 1

The shared `rove_audio::effect_adapter::Adapter` now maps four inventory
components to trusted native registry engines: stereo-width to stereo_width,
crossfeed to stereo_crossfeed, transient-shaper to transient_shaper, and
harmonic-exciter to harmonic_exciter. All four have neutral defaults,
independently owned fixed-size state, 5 ms sample-counted base ramps, and
separate signed normalized modulation offsets. Registry descriptors share the
adapter's control specifications; the macOS library categorizes the engines.
Fixed native state is included in resource accounting. The transient detector
uses fixed 1 ms and 50 ms follower time constants, and filter coefficients use
backward-Euler approximations. The exciter is not oversampled. Audio input is
normalized by the underlying kernels and output is not necessarily peak-limited.

Regression tests cover registry creation, invalid controls, block partitioning,
prepare/reset, separate modulation and instance isolation at 8, 48 and 192 kHz.
These are source-level integrations awaiting compiled workspace validation.
No inventory qualification status is promoted; bundled cartridge releases,
end-to-end audition and measured target CPU/latency remain separate work.

### Native effect adapter batch 2

Added morph_filter, noise_gate and downward_expander to the shared adapter,
registry, resource accounting and macOS library hierarchy. Morph filter uses
independent channel integrators and clamps normalized cutoff at 0.45 before
the upstream tangent approximation. Noise gate uses the linked peak of its
own stereo input (not an external sidechain); its fixed opening and closing
time constants are 2 and 30 ms, and hysteresis is a fraction of the open
threshold. Expansion is the existing linear-domain gain law, with fixed
5 ms attenuation time constant and adjustable recovery. Both retain gain and
detector state while applying validated controls; gate hold is capped when
changed. All three expose bounded live controls, independent normalized
modulation and neutral defaults. Extended the registry regression tests and
added a quiet-signal attenuation/channel isolation test. No new dependencies,
harness changes or qualification promotion. Compiled verification pending.

### Native effect adapter batch 3

Added three_band_eq, multiband_compressor and multiband_expander using
the existing complementary crossover and linked stereo dynamics. The
crossover coefficients are sample-rate-adjusted backward-Euler one-poles
at nominal 200 and 2000 Hz, with shallow overlapping bands. EQ has three
independent gains; dynamics share threshold and strength/ratio settings
across the three independently detected bands. They are linear-amplitude
controls, not dB-ratio or steep mastering crossovers. All have a parallel
dry/wet control, neutral defaults, 5 ms ramps and normalized modulation.
Band history is retained during control changes; fixed state is included
in the existing native reservation. Extended the registry test matrix to
ten engines and added neutral reconstruction coverage. No qualification
promotion or harness changes. Compiled verification pending.

### Declarative native DSP integration toolkit (v1)

migration/native-effects.json is the reviewed source for the ten existing
small stereo adapter identities, parameter order, ranges, defaults, units
and browser categories. tools/dsp_codegen.py validates the manifest and
regenerates Rust catalog and descriptor modules plus the marked Swift
category region. Default mode checks drift; --write writes only these
three outputs. Rustfmt is required; generated Rust must stay under the
existing 400-line limit. The registry factory, resource accounting and
shared regression matrix now enumerate the generated Effect catalog.
Kernel implementations remain handwritten and compiler exhaustiveness
checks require a real implementation for each new variant. No automatic
upstream license approval, benchmark, cartridge publication or DSP
qualification. Run python3 tools/test_dsp_codegen.py, then
python3 tools/dsp_codegen.py --write and the unchanged harness.
Generated output is checked in; no generation runs in the audio callback.
Compiled and Python execution verification pending on the actual checkout.

The convenience entry point is python3 tools/dsp_pipeline.py. It runs
manifest tests, generated output drift checks and the existing diagnostic
runner, reporting a nonzero exit if any stage fails. --write explicitly
regenerates owned files; --metadata-only omits workspace diagnostics.
No protected harness code is changed, and the pipeline does not commit,
push or promote qualification. The runtime descriptor macro reduces
one generated registry entry to one line; the generator still rejects
any Rust output exceeding the existing source-size ratchet.

### Native effect adapter batch 4

Eight additional cartridges: peak_eq_bank, vowel_morph, adaa_hard_clip,
adaa_soft_clip, adaa_rectifier, sine_tremolo, sine_ring_mod, sine_auto_pan.
The peak bank uses three fixed overlapping sndkit peak sections at
250/1000/3000 Hz; independent residual gains are parallel, not cascaded
parametric EQ. Vowel morph crossfades two original prepared five-formant
banks, avoiding live coefficient replacement. ADAA uses fixed curves and
drive 8, with bounded input gain before the shaper and a direct dry/wet
blend; partial wet settings are not latency-aligned. The three sine
effects use the existing Plaits sine lookup. All controls are live,
sample-ramped and modulatable; defaults are dry or zero depth. Filter
banks allocate only at construction/prepare, and their heap payload is
included in native resource accounting. Registry and category metadata,
shared partition/reset coverage, and neutral/active regression tests
are updated. Existing source licenses remain intact; no new dependencies
or protected harness changes. Compiled verification and qualification
remain pending.

### Native effect adapter batch 5

Eight delay-family cartridges: sndkit_chorus, daisy_flanger,
daisy_stereo_chorus, daisy_phaser, clock_delay, multi_tap_delay,
comb_filter and stereo_decorrelator. Existing Daisy delay engines now
accept generic mutable storage with borrowed compatibility aliases,
allowing owned preallocated buffers without self-references or unsafe
code. Phaser retains its single integer allpass stage, not a multistage
analog emulation. Stereo chorus uses two independently swept mono-input
engines with a stereo dry path. Clock delay uses an internal BPM pulse
and continuous beat ratio, not transport or external clock sync.
Multi-tap uses fixed 60/120/180 ms mono-fed stereo taps; the comb is
a fractional-delay adaptation using the shared DelayCursor.
All controls use bounded ranges, shared ramps and normalized modulation.
Memory is conservatively sized for 192 kHz and accounted per effect;
no buffer allocation occurs in the sample path. Added neutral and
impulse-tail regression tests, registry and category metadata.
No new dependencies, protected harness changes or license imports.
Compiled verification and target qualification remain pending.

### Native effect adapter batch 6

Eight space and pitch cartridges: allpass_diffuser, spring_reverb,
plate_reverb, shimmer_reverb, pitch_octave_up, pitch_octave_down,
pitch_fifth_up and short_convolution. Existing diffuser, spring, plate
and pitch engines support owned storage while retaining borrowed aliases.
Static tank/diffusion settings and pitch ratios avoid abrupt changes to
prepared feedback networks; dry/wet and shimmer amount remain live.
Shimmer combines a wet plate tail with a feedforward octave component.
The short convolution uses an original sparse 64-sample IR and a
128-point overlap-add engine with 64 samples of buffering latency.
Its dry path is not latency aligned; no external IR loading yet.
Memory is reserved conservatively at the maximum supported rate.
Added registry, category and wet-response tests. No new dependencies,
external source imports or protected harness changes. Compiled
verification and qualification remain pending.

### Native effect adapter batch 7

Seven streaming spectral cartridges: spectral_gate, spectral_blur,
magnitude_freeze, phase_freeze, spectral_dynamics, harmonic_mask,
spectral_delay. Uses the existing 256-point half-overlap STFT and
original ROVE frame kernels with independent stereo state. Capture
controls act at hop boundaries; phase freeze uses adjacent frames.
Spectral delay owns a prepared 32-hop complex history with increasing
bin delays, and retains the borrowed-storage API. Wet latency is 256
samples before additional delay; the direct dry path is unaligned.
Harmonic masking requires a supplied fundamental; no pitch detection.
Controls are frame-sampled except for the per-sample wet blend.
Added memory accounting, registry metadata and streaming regression
tests. No new dependencies, protected edits or qualification promotion.
Compiled verification and synchronous FFT peak-cost tests remain pending.

### Native effect adapter batch 8

Five additional cartridges: live_grain_cloud, reverse_grain_cloud,
capture_loop, lookahead_limiter and partitioned_convolution.
Live grains use an eight-voice pool and a bounded mono recording history;
forward/reverse selection is fixed by cartridge, with live density,
duration, capture freeze and wet blend. Capture loop latches its length
on freeze and uses an overlapping seam; it is not a file-backed sampler.
The lookahead limiter retains its stereo-linked peak queue, with live
ceiling/release and 128 samples of wet latency. Only fully wet operation
enforces the sample-peak ceiling; no true-peak or aligned dry-path claim.
Partitioned convolution uses an original sparse 1024-sample IR with
64-sample buffering; external IR selection remains separate.
Generic owned-buffer engines retain the existing borrowed aliases.
Added registry, resource, capture, limiter and convolution tests.
No dependency or protected harness changes. Compiled verification pending.

### Native signal adapter batch 9

Thirteen sample-domain signal cartridges: sndkit_metro, trigger_divider,
euclidean_rhythm, timed_gate, probability_gate, trigger_random,
random_line, random_jitter, trigger_counter, kastle_rungler,
table_sequence, triggered_ahr and exponential_ahr. Reuses existing
sndkit/Soundpipe/Bastl kernels and registers typed trigger/gate/CV ports
through the existing SignalProcessor path. All have independent fixed
state, deterministic reset, finite parameter checks and live controls.
Clocked processors detect rising edges; free-running processors expose
reset only. Euclidean patterns update on the next clock; envelope
settings latch on retrigger. Table sequence uses an original fixed
eight-step table, not a user-editable note sequencer. Random seed is
fixed for reproducibility. Resource accounting, library hierarchy and
registry/behavior regression coverage included. No dependencies,
protected harness edits or qualification promotion. Compiled verification pending.

### Native instrument adapter batch 10

Ten MIDI instrument cartridges: harmonic_bank, sndkit_fm_pair,
floating_wavetable, glottal_voice, oral_voice, collision_shaker,
struck_membrane, struck_metal_bar, water_drop and particle_cloud.
Existing DSP kernels are reused with original analytic wavetable
data. First version is monophonic, last-note priority without
held-note fallback. Gain is live and smoothed; two timbre controls
latch at note-on. Percussion has a bounded two-second tail and
ordinary note-off does not truncate it. Sustained engines have a
short attack/release. All-notes-off releases the matching channel.
Prepared memory is reused at note-on; coefficient preparation and
reset work are bounded but not yet timing-qualified. No new external
source imports, dependencies, protected changes or production
qualification. Registry, hierarchy, resource accounting and MIDI
render/prepare regression tests included. Compile validation pending.

### Native waveguide instruments

Bowed String and Reed Pipe reuse the coupled physical excitation kernels.
The generic storage engines retain their original borrowed aliases and
allow note-on retuning within a preallocated 8192-sample ring. Reset
clears that ring without allocation; damping and integer delay make
tuning approximate, especially at extreme MIDI pitches. Output DC
blocking and seeded excitation variation are included. Monophonic with
note-latched controls; not calibrated acoustic models. The existing
instrument regression sweep now covers both voices. Compilation pending.

### Extended control cartridges

Nine multiport clock/CV cartridges: kastle_swing, kastle_pattern,
kastle_sequencer, plinky_traversal, plinky_random_arp, cv_threshold,
trigger_switch, signed_increment and quantized_glide. Reuses Bastl,
Plinky, sndkit and Soundpipe code already present in the library.
Swing uses an explicit expected clock frequency; early pulses replace
pending events. Kastle sequencer exposes held CV, trigger and preview
CV from a fixed 16-step starting pattern. Plinky traversal exposes
normalized step index and boundary; Random Slots uses a configurable
8-bit mask, not MIDI held-note routing. Quantized Glide accepts value
and phase CV with a fixed table. All use bounded state, reset and
validated typed inputs/outputs. New regression tests cover multiport
values, random bags and increment edge detection. No new dependencies
or protected harness changes. Compiled verification pending.

### Stereo-pair spectral and onset effects

Three new effects use existing cross-synthesis, complex morph and flux
analysis kernels. Left is carrier, right is modulator; wet output is
mono duplicated to both channels. The dry path preserves stereo and
is unaligned with the 256-sample spectral buffering. The onset gate
uses mono flux and a linear gain decay applied to the live stereo
input; detection has hop-dependent delay and does not provide beat
tracking. Variable-hop phase vocoder is not forced into a fixed-rate
callback. Added endpoint and neutral regression coverage. Compiled
verification and real-time cost remain pending.

### Built-in sample voices and exponential CV map

Sample Grain Bank uses the existing immutable Cloud and GrainPool with
original built-in analytic waveform tables; Sample Loop Bank uses the
existing seam-overlap LoopPlayer. Neither loads user audio files yet.
Both are monophonic with note-latched controls, bounded memory and
pitch limits from the underlying sample increments. Exponential CV Map
uses a prepared sndkit exponential table with mirrored concave response,
linear-to-shaped blending, bipolar symmetry and live output scaling.
Reset does not rebuild or allocate the stateless table. Existing generic
MIDI and signal regression sweeps include the three new cartridges;
curve endpoint and monotonicity tests added. Compile verification pending.

### CV conditioning and preparation audit

Two Soundpipe-backed control cartridges, CV Track and Hold and CV
Portamento, add gated tracking and half-time smoothing. The pole is
recomputed only when the time control or sample rate changes. Tests
cover tracking, reset, instantaneous response and three-rate half-time.
The effect adapter now rejects failed kernel initialization instead of
reporting success with a silent dry fallback. Fixed the plate test's
borrowed diffuser import and exact zero-wet bypass for delay effects
with finite above-unity input. These are source-level corrections;
compiled validation remains pending. No new dependencies or harness
policy changes.

### Standalone DaisySP and Warps character effects

Nine cartridges reuse already-pinned kernels: Daisy Decimator,
Wavefolder and Overdrive, plus Warps Cross Fold, Analog Ring,
Digital Ring, XOR, Comparator and Crossfade. Left/right are the two
Warps inputs; wet is duplicated mono. These are scalar effects,
not full oversampled Warps ports. All use bounded inline state,
shared ramps and modulation, and exact zero-wet bypass. No new
third-party imports or protected changes. Compiled verification pending.

### Accelerator checkpoint: public borrowed aliases and native ScanCode

The supplemental inventory reader now accepts a public storage-specializing
alias only if it resolves to a locally declared public struct or enum.
The 12 aliases introduced by prepared storage refactors no longer produce
false missing-declaration findings. All 83 current inventory entries pass
source inspection; qualification stays unqualified. Added positive and
negative inventory regressions to the supplemental Python pipeline. Native
ScanCode discovery also supports an explicit executable path and the existing
isolated ~/.venvs/scancode installation; automatic Docker inspection failure
falls back to native, while forced Docker remains strict. Regression tests
exercise discovery and fallback without pretending to execute ScanCode.
No production DSP source, dependency, qualification or harness-policy edits.
Compiled and real external-tool verification remain pending.

### Candidate tone and control utility batch

Ten additional audio effect cartridges expose existing kernels: two stmlib
one-pole responses, SVF notch and all-pass, a tunable sndkit peak EQ and
single formant, fixed 10 Hz DC rejection, and three direct waveshaping curves.
All default to exact finite dry bypass; stereo state is independent. The
one-pole and SVF cutoff is limited to 0.4 times the live sample rate; sndkit
center/bandwidth to 0.425. The tunable biquad recomputes coefficients only
when settings change, so modulation still needs target CPU and stability
measurements. The direct shapes do not use ADAA or oversampling.

Five typed control cartridges expose Daisy dual sample/track hold, seeded
Dust triggers with amplitude CV, stmlib bipolar step quantization, live
deadband and gate-edge splitting. Quantizer configuration changes reset its
bin memory; deadband changes retain state. Dust has an expected rate in Hz
and a low sample between emitted events. Added a public validated deadband
threshold setter to the pinned kernel; this is a host adaptation, not a
new upstream import. Resource accounting uses existing inline adapter
reservations. The library taxonomy and expected registry now contain 171
IDs, including 68 generated native effects. The 93 tracked kernel
inventory entries remain unqualified. Added frequency response, exact bypass,
transfer, typed port/reset, deterministic dust and threshold regression tests,
plus supplemental static catalog/registry/UI consistency tests.

Validation here: 41 Python tests and all 93 source inventory records pass;
the generated artifacts are source-render consistent. Rust compilation,
formatting, Clippy, realtime measurements, audio audition and UI execution
remain unverified, so this batch stays on its own development branch until
the unchanged quality gate can be run. No dependencies or protected policy
files are modified.
