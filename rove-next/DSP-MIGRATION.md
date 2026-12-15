# Shared DSP migration ledger

The simulator is the functional qualification target. Physical measurements are
separate from software acceptance. A similar algorithm is not an upstream port.

## Verified source declarations

| Family | Pinned source | Existing implementation | Remaining evidence |
| --- | --- | --- | --- |
| stmlib | e3bd7c9cc00e4364166f9905c0509b6ffd0535ec | Random, gate, hysteresis, BLEP, interpolation; utility, pitch LUT, DC blocker, OnePole, SVF subsets | Independent C++ vectors and remaining primitive inventory |
| Plaits | eurorack f4cfa7697095a28d292bff758beb51deb49b5a86 | Variable-shape oscillator audio subset; pinned sine LUT, phase modulation, magic-circle and eight-shape oscillator primitives | Complete engine inventory, auxiliary outputs, controls and reference renders |
| MSFA | f67d41d313b7dc85f6fb99e79e515cc9d208cfff | Patch decoding, FM, envelopes, LFO, voice and poly modules | Per-algorithm reference renders and full patch behavior |

Source declarations are taken from the current Rust headers; they do not
establish complete upstream parity.

## Mutable Instruments migration queue

Audit Plaits, Braids, Rings, Elements, Clouds, Beads, Warps, Tides, Stages,
Ripples, Streams, Veils, Marbles, Grids, Peaks, Frames, Blinds, Ears and Shelves.
Locate the actual available upstream source and license for each before porting.
Do not assume that every commercial module has published firmware.

## Acceptance per engine

- Record exact upstream repository, revision, files and applicable notices.
- Enumerate algorithms, modes, controls, ranges, ports and saved state.
- Preserve upstream behavior or explicitly document intentional adaptations.
- Use safe bounded Rust and existing SDK contracts; no callback allocation.
- Compare independent upstream reference renders at supported sample rates.
- Test invalid controls, independent instances and block partition behavior.
- Register reusable engine capabilities before publishing cartridge interfaces.
- Run the existing fast and full harness on the exact candidate revision.

## Additional library candidates

Review DaisySP, Soundpipe, STK, Faust libraries, Surge XT, ChowDSP,
VCV Rack modules, ZynAddSubFX, FluidSynth and Rubber Band individually.
These are candidates, not approved dependencies. License compatibility,
distribution obligations and dependency policy require review before import.

### Phase 1B primitive batch

Pinned stmlib `dsp/dsp.h`, `dsp/rsqrt.h`, `dsp/units.h`, `dsp/units.cc` and `dsp/filter.h` were inspected. The new Rust modules retain the original MIT notices. Each pitch table preserves the 256 explicit upstream binary32 values; the declared 257th implicit zero is deliberately excluded. Input bounds, explicit error returns, and per-instance state are intentional adaptations. Filters currently expose supplied coefficients and the dirty tangent approximation; the remaining frequency approximations and filter variants are not claimed. No full module parity or independent upstream reference execution is asserted.

### Plaits engine inventory and sine batch

The pinned `plaits/dsp/voice.cc` registers 24 slots. The three six-operator slots share one implementation but select different patch banks.

| Slots (zero-based) | Upstream engine | ROVE source-port status |
| --- | --- | --- |
| 0–1 | Virtual analog VCF, phase distortion | VCF and phase distortion DSP/cartridge implementations |
| 2–4 | Six-op FM (three banks) | Plaits floating-point voice and three ROVE starter-bank cartridges; original bank assets and qualification pending |
| 5–7 | Wave terrain, string machine, chiptune | Terrain, string machine and chiptune DSP/cartridge implementations |
| 8 | Virtual analog | VA_VARIANT 2 DSP/cartridge implementation; reference and runtime gates pending |
| 9–12 | Waveshaping, FM, grain, additive | FM, waveshaping, grain and additive DSP/cartridge implementations |
| 13–15 | Wavetable, chord, speech | Factory wavetable and chord DSP/cartridge; speech phoneme DSP/cartridge subset |
| 16–20 | Swarm, noise, particle, string, modal | Swarm, noise and particle DSP/cartridge implementations; modal DSP/cartridge implementation; physical string DSP/cartridge implementation |
| 21–23 | Bass drum, snare, hi-hat | DSP/cartridge implementations; qualification pending |

The sine batch preserves all 641 explicit binary32 samples from
`plaits/resources.cc`, and ports interpolated, raw and phase-modulated lookup
from `plaits/dsp/oscillator/sine_oscillator.h`. The oscillator exposes
per-sample frequency and quadrature rather than the original block renderer;
the magic-circle oscillator now additionally provides explicit block-rate
normalization and interpolated frequency/amplitude. LUT oscillator block ramps
and complete voice behavior remain pending. No independent C++ reference render has yet been executed.

### Eight-shape oscillator batch

Ported the sample recurrence from pinned `plaits/dsp/oscillator/oscillator.h`:
impulse train, saw, triangle, variable slope, square, bright square, dark square
and integrated square-triangle. Reuses the pinned stmlib BLEP/BLAMP routines.
The API accepts explicit per-sample controls rather than implicit upstream
block ramps. Zero-frequency crossing and abrupt PWM are bounded; reverse
frequency is rejected for the three filtered square shapes because the
original signed integrator is unstable in that domain. These are explicit
adaptations, not full oscillator or engine parity. Independent upstream vectors
and runtime/cartridge integration remain pending.

### Virtual analog batch

The pinned `virtual_analog_engine.h` selects VA_VARIANT 2. Its detuning
intervals, two synchronized auxiliary oscillators, notch-saw and synchronized
square main output, and gain ramps are implemented in a shared DSP engine.
The original variable-saw recurrence is separately reusable. ROVE uses the
actual configured sample rate instead of the original 47872.34 Hz hardware
clock correction. Oscillator parameters now interpolate from upstream initial values across
blocks alongside the gain ramps, using bounded per-sample controls. ROVE
permits 1–128 frames per call instead of the firmware's usual 12-frame block;
exact reference behavior at matching block sizes still requires comparison.
No full Plaits voice/LPG, runtime registration or independent reference
comparison is claimed.

### ROVE audio adapter

The VA variant 2 signal paths now have a four-voice SDK Processor adapter in
rove-audio. MAIN and AUX map to separate output planes. Per-sample rendering
and external sample-counted ramps preserve SDK block partition independence.
The ADSR, MIDI voice allocation, and polyphony are ROVE adaptations rather than
original Plaits voice/LPG behavior. Runtime registry and the ROVE Analog release-1 cartridge are implemented.
The catalogue gate requires its presence and audition; the processor's fixed
instance storage is included in logical resource admission. No timing guarantee or upstream reference pass is claimed.

### Phase distortion and two-operator FM batch

The pinned `engine2/phase_distortion_engine.cc` and `engine/fm_engine.cc`
signal paths are ported to shared DSP. Both expose MAIN and AUX with parameter
ramps. The FM implementation retains the 130 explicit ratio-table entries
and four FIR coefficients, fixed-point carrier/modulator/sub phases, signed
feedback modes and 4x oversampling. Phase distortion adds phase output to the
existing variable-shape oscillator and uses synced/free-running paths with
2x oversampling and the upstream two-sample average. Intentional adaptations:
actual configured sample rate, bounded phase/PWM handling, explicit signed
phase wrapping and zero-initialized FIR memory. Runtime registration and release-1 ROVE Feedback FM and ROVE Phase Warp
cartridges now reuse the four-voice ROVE adapter and fixed instance memory
admission. They are required in the catalogue audition gate. Allocator checks
and independent C++ reference comparisons remain pending. No full voice or original firmware parity is claimed.

### Waveshaping and additive batch

Pinned waveshaping and additive engines now expose dual-output DSP paths.
Waveshaping preserves five original 257-entry signed transfer curves and two
516-entry guarded fold curves, with Hermite lookup and spectral attenuation.
Additive preserves the three 12-slot Chebyshev oscillator banks, 24 integer
partials on MAIN and eight selected organ harmonics on AUX, including the
original block-rate amplitude normalization and per-partial Nyquist taper.
Zero-initialized state, actual sample rate, bounded lookup indices and existing
oscillator control limits are intentional adaptations. Additive normalization is block-dependent; the SDK adapter now caches an
internal 12-frame render per voice, independent of host block boundaries.
Spectral control changes take effect at the next internal boundary (up to
11 samples); envelope and gain remain sample-rate. ROVE Wavefold and ROVE
Partials release-1 cartridges are registered and required by catalogue tests.
Independent upstream reference renders and SDK test execution remain pending.

### Grain synthesis batch

Pinned grain_engine.cc, grainlet_oscillator.h and z_oscillator.h are ported
as a dual-output DSP subset. MAIN combines two windowed-sine Grainlets;
AUX uses the synchronized Z oscillator. Both use the upstream reset BLEP,
subsampled control interpolation and pitch-dependent one-pole high pass.
The high-pass dirty tangent is bounded, FIR/phase state is initialized,
and the actual configured sample rate is used. ROVE Grainlets release 1 is registered using the shared four-voice adapter,
with fixed instance admission and mandatory catalogue coverage. Independent
reference comparison and execution of the Rust harness remain pending.

### Factory wavetable batch

All 25,344 signed values from pinned wav_integrated_waves are imported as
192 immutable 132-entry waves (128 plus four guards). The engine implements
Hermite interpolation, eight-corner terrain interpolation, mirrored bank
selection, the fourth factory bank permutation, two-stage coordinate smoothing,
quantization, differentiation and quantized AUX output. Actual sample rate,
bounded frequency and explicit safe indexing are adaptations. User-uploaded
wave maps and independent reference renders remain pending. ROVE Wave Atlas
release 1 is registered and mandatory in catalogue tests. Wavetable control
prefiltering uses the fixed 12-frame internal cadence, independent of host
block sizes, with at most 11 samples of control latency.

### Chord synthesis batch

Pinned chord_bank.cc, chord_engine.cc, string_synth_oscillator.h and
wavetable_oscillator.h are implemented as a shared DSP subset: 11 default
chords, hysteretic selection, continuous five-voice inversion, root mask,
eight divide-down registrations, 15 original integrated wave selections,
and per-voice crossfades. The divide-down oscillator is independently
reusable. The alternate compile-time chord bank and independent upstream
reference renders are pending. ROVE Chord release 1 is registered, with
four root-note instances (five internal chord voices each), fixed 12-frame
control cadence, instance memory admission and mandatory catalogue coverage.

### String machine and chiptune batch

Pinned engine2/string_machine_engine.cc and fx/ensemble.h: eleven registrations,
four divide-down chord voices, two dirty NaiveSvf low-pass filters, stereo
crossmix, original six chorus taps and 1024-float delay memory. Chorus delay
lengths retain source sample counts; LFO increments are sample-rate adjusted.

Pinned engine2/chiptune_engine.cc, arpeggiator.h, super_square_oscillator.h
and nes_triangle_oscillator.h: five hard-sync pulse voices, 32-step triangle
bass with high-frequency crossfade, chord inversion, twelve clocked patterns
and optional decay envelope. Explicit trigger API replaces firmware flags.
Arpeggiator range changes clamp the flattened index, and random retry is
bounded with per-instance state. These are intentional adaptations. ROVE String Machine and ROVE Chiptune release 1 are registered. String
Machine uses the 12-frame internal control cadence. The chiptune cartridge
currently exposes the unpatched chord path; external clock routing and decay
controls are not yet exposed. All shared Plaits voice engines are now boxed
and allocated in prepare, moved between parked and active slots without
allocation or deallocation during note/render callbacks. Admission counts the
fixed adapter and four model-specific heap payloads, excluding allocator
metadata. No independent C++ reference or Rust harness pass is claimed.

### Swarm and clocked noise

Pinned swarm_engine.h/.cc and noise_engine.cc, clocked_noise.h: eight
ranked saw/sine grain voices with burst/glissando behavior, dual sample-and-hold
noise clocks with BLEP and white-noise crossfade, three retunable SVFs,
LP/BP/inverted-HP morph and dual-band auxiliary. Local random streams replace
the upstream global generator. Accurate tangent coefficients retain the source
binary32 values; resonance up to 2048 is supported, and cutoff is bounded.
Runtime cartridge registration and independent reference checks remain pending.

### Particle synthesis

Six random impulse/resonator paths, raw pulse AUX, post low-pass and original
seven-line modulated diffuser are ported from particle_engine.cc, particle.h,
and diffuser.h. The diffuser keeps 8192 signed 12-bit-scaled storage samples,
source delay lengths and the 32-sample cosine control cadence; LFO rate is
adapted to configured sample rate. Random state is local and density/cutoff
are bounded. Runtime integration and reference comparisons remain pending.

### Stochastic cartridge integration

ROVE Swarm, ROVE Noise and ROVE Particles release 1 are registered and included
in catalogue qualification. All three render on the fixed 12-frame internal
cadence, use prepared model-specific storage, and count the complete particle
diffuser payload in admission. The adapter dispatch is split into its own
module to preserve the source-size ratchet. The cartridges expose continuous
(unpatched) synthesis; burst, sync and clock routing remain DSP-level APIs.
Determinism/partition and output-energy regression tests are added but not run.

### Modal resonator batch

Pinned physical_modelling/resonator.h/.cc, modal_voice.cc, engine/modal_engine.cc
and noise/dust.h: original 65 stiffness table entries, harmonic compensation,
24 resonant modes in six four-mode groups, source cosine amplitude recurrence,
fast tangent coefficients, mallet and dust excitation, accent, brightness,
damping and filtered-excitation AUX. The explicit endpoint guard, bounded
frequency and per-instance RNG are adaptations. Resonator also accepts external
excitation as an independent DSP primitive. Runtime publication and independent
reference comparison are pending.

### Compatibility review

The preceding CI run 49579406856 failed; job logs were unavailable (404).
Source review found platform sqrt calls in no_std DSP and unchecked dynamic
indexing in several recent ports. Replaced these with a bounded reciprocal
square-root refinement and checked access, preserving all harness rules.
This addresses identified issues, not proof of the CI failure's exact cause.
Full compilation and lint verification still required.

### Resonator cartridge

ROVE Resonator release 1 is registered independently of the existing ROVE Modal
instrument. MIDI note-on/retrigger schedules mallet excitation at the next
12-sample internal block, with velocity as accent; continuous dust mode and
external excitation remain DSP APIs. Prepared voice memory is included in
admission. Added deterministic retrigger and partition regression coverage.
CI and upstream reference verification remain required.

### Physical string modelling

Pinned physical_modelling/string.cc, string_voice.cc, delay_line.h and
engine/string_engine.cc: 1024-sample waveguide, 256-sample dispersion allpass,
curved bridge, fractional Hermite delay, low-pitch linear resampling, original
257-value SVF tuning compensation table, damping/freeze morph, dust/noise
excitation, three rotating string voices and 16-entry pitch history.
Safe delay bounds and startup pitch handling are explicit adaptations; no
upstream parity claim. Runtime registration and harness execution pending.

### Bass drum synthesis

Pinned bass_drum_engine.cc, analog_bass_drum.h, synthetic_bass_drum.h and
fx/overdrive.h: analog pulse/diode resonator, attack and feedback FM, tone
filter and original overdrive; synthetic distorted sine, transistor VCA,
body and transient envelopes, click and attack noise, independent MAIN/AUX.
Explicit trigger/accent, actual sample rate, bounded SVF Q and phase,
initialized transient state and per-instance RNG are adaptations. Source
pulse durations are sample-rate scaled; coefficient bounds protect low-rate
operation. Runtime registration and independent reference checks pending.

### String and bass cartridge integration

ROVE String Resonator and ROVE Bass Drum release 1 use the existing prepared
voice adapter. MIDI note/retrigger supplies the strike and velocity accent
at the next 12-sample block. The string adapter admits all three internal
strings per prepared MIDI voice. The bass cartridge exposes independent
analog and synthetic outputs; MIDI pitch follows the existing synth adapter.
Both are included in required catalogue coverage and partition/retrigger
regression tests. Continuous unpatched excitation remains a DSP API.
Compilation and reference comparison have not been verified.

### Snare and hi-hat synthesis

Pinned analog_snare_drum.h, synthetic_snare_drum.h, hi_hat.h and engine wrappers:
five analog shell resonators, clipped excitation, filtered noise; coupled
1:1.47 synthetic drum oscillators with 40–70 ms noise hold, independent decay
and FM. Hi-hat MAIN uses six fixed-point square sources and Swing VCA; AUX
uses three square/saw ring-mod pairs and two-stage decay. Both retain clocked
noise mix and post high-pass. Runtime cartridges ROVE Snare Drum and ROVE Hi-Hat
use the prepared four-voice MIDI adapter with 12-frame strike scheduling.
Explicit sample-rate scaling, bounded Q/cutoff and per-instance RNG are ROVE
adaptations. Synthetic snare's alternating low-level decay uses persistent
sample parity; ring-mod controls use the existing per-sample oscillator.
Sustain is a DSP-only path. Added regression tests, not executed. Previous
CI failed on Linux and macOS; log retrieval returned 404. No harness change.

### Virtual analog VCF and wave terrain

Pinned engine2/virtual_analog_vcf_engine.cc: variable-shape saw/pulse and
sub oscillator, two cascaded SVFs, resonance and filter slope morph, soft
clipping, LP MAIN and HP AUX. Pinned engine2/wave_terrain_engine.cc: five
analytic terrains and three differentiated factory wavetable terrains,
magic-circle trajectory, radius and offset, two-times oversampling, sine AUX.
A ninth 64x64 signed-byte terrain can be supplied as borrowed DSP data;
cartridge asset import is not implemented. Endpoints are bounded and actual
configured sample rate is used. ROVE Analog VCF and ROVE Wave Terrain are
registered, with prepared voice memory and mandatory catalogue coverage.
The descriptor constructor consolidates repeated metadata without changing
existing IDs or controls. Added regression tests; compilation and reference
comparison remain pending. CI 49592502495 failed and its logs returned 404.

### Speech phoneme synthesis

Pinned naive_speech_synth.cc, sam_speech_synth.cc, lpc_speech_synth.cc and
lpc_speech_synth_controller.cc: original five-by-five naive formant sets,
17 SAM phonemes plus guard, amplitude LUT, 15 LPC phonemes and the original
excitation pulse. Glottal pulse, five band-pass filters, three synchronized
formants, tenth-order lattice, BLEP resampling and double smooth-step model
crossfade. ROVE maps normalized harmonics to the phoneme-only group 0..2.
TI ROM word data has separate provenance and is not included pending
redistribution-rights review. Word-bank decoder/controller and full slot
parity are pending. Runtime cartridge and Rust/reference validation pending.

### LPC decoder and phoneme cartridge

The caller-owned LPC10 decoder retains source energy/period/reflection LUTs,
LSB-first byte reading, repeat, silence and stop-marker semantics, with
explicit truncation/capacity errors. It does not redistribute TI ROM data.
ROVE Phonemes release 1 is registered, with four prepared voices, 12-frame
cadence, MIDI consonant trigger and catalogue coverage. Word sequencing,
prosody controls and asset import remain outstanding; the speech slot is
partial, not complete. Tests are added but have not run.

### Six-operator FM primitives

Pinned fm/algorithms.cc/.h, operator.h, dx_units.h/.cc and envelope.h.
All 32 exact source opcode rows are retained; scalar sample-major rendering
supports feedback spanning multiple operators (algorithms 4 and 6), unlike
the existing MSFA scalar implementation. Includes original gain interpolation,
phase order, DX parameter LUTs, operator/pitch envelope rate and level maps,
keyboard/velocity scaling and envelope scrubbing. No new dependencies.
No preset data imported. Voice/LFO integration and qualification pending.

### Six-operator voice and three starter banks

Pinned fm/voice.h and lfo.h: six envelopes plus pitch envelope, rate and
keyboard scaling, velocity sensitivity, modulator-only brightness,
fixed/ratio tuning, LFO pitch/amp modulation, gate/retrigger and optional
sustain scrubbing API. Uses the existing validated DX-format Patch codec.
ROVE FM Bass, Keys and Texture release 1 each select 32 original starter
recipes covering all 32 algorithms; no original Plaits presets are copied.
Upstream resources/fm_patches.py selects DX7 ROM and other collections;
commercial redistribution rights must be reviewed separately. ROVE latches
patch selection on note-on and maps MIDI gate to the FM voice on its fixed
12-frame cadence; MAIN/AUX are identical. The existing four-voice adapter's
outer ADSR limits release to 200 ms, unlike upstream FM envelope behavior.
This is not upstream two-voice staggered scheduling or complete bank parity.
Patch setup is allocation-free but not yet timing-qualified. DX patch asset
import, native long-release retirement, Super Synth integration and full
Rust/independent reference qualification are pending. Added 96-patch codec
and render regression coverage, not executed.

### Prepared FM banks and caller-supplied imports

Starter recipes are now expanded during preparation into 32 validated patches
per prepared MIDI voice. Rendering selects a cached patch rather than running
the editor and codec repeatedly in a note callback. Voice reassignment resets
the selection and synthesis state without rebuilding the bank. Resource
admission includes the inline bank storage through the existing
`size_of::<BankVoice>()` accounting (4,992 bytes of patch payload per voice).
The DSP API accepts caller-provided DX7 bulk SysEx using the existing strict
checksum and parameter validation; a rejected packet preserves the previous
bank and active selection. Accepted imports reset synthesis state and must
be applied outside audio processing. No external preset data is shipped.
The API is not yet exposed to the runtime cartridge asset loader or UI.
Added import/rollback/reassignment tests. Compilation, lint, actual callback
allocation and timing, native FM release, and independent reference checks
remain unverified. No harness or dependency policy changed.

### Native release and cartridge FM assets

The three six-operator cartridges now use their native operator envelope
amplitude instead of the generic ROVE ADSR and extra linear velocity gain.
The generic envelope still tracks note state for gate routing. After note-off,
the prepared voice is retained until its six operator release segments finish,
then faded over 5 ms before returning to the parked pool. ROVE caps a released
voice at 30 seconds plus that fade to guarantee bounded retirement even for
nonzero DX release levels or pathological release rates. Held voices remain
unaffected. This is a ROVE lifecycle policy, not exact Plaits voice scheduling.

Caller-supplied 4,104-byte DX7 bulk packets can be embedded as canonical hex
in `ROVE-FM-BANK 1` payloads. The author source uses the existing bank section;
the runtime serializes them as `ROVE-PRESET 4` and `ROVE-CARTRIDGE 5`
(`mode fm-bank`). The three FM model IDs alone accept these banks, while
sample-bank and ordinary builtin formats retain their previous versions.
No path, media-store permission, or executable code is accepted. The runtime
factory sets an immutable bank before preparing the independent processor;
all four prepared voices receive the validated bank. Logical admission
conservatively reserves one extra 4,104-byte packet for FM models, alongside
their prepared patch caches and state text. No external preset data shipped.

Added tests for the author/installer/preset round trip, checksum rejection,
factory rendering, isolated audition, release past 200 ms, bounded retirement,
and host partition independence. The tests have not executed in this session;
Rust formatting, compilation, Clippy, callback allocation, timing, and full
upstream numerical parity still require the unchanged harness. GUI file
selection and named patch browsing are not yet exposed.

### LPC word assets and selectable Plaits workspace

Implemented bounded caller-owned LPC word playback: up to 256 decoded
frames, 25 ms nominal LPC frame duration, interpolated energy/pitch/lattice
coefficients, BLEP resampling, independent pitch, formant, speed and
prosody, and an implicit silent frame with terminal fade. Preparation
decodes the supplied word once; each MIDI voice owns independent playback
state and preserves its decoded word across reassignment. A held voice is
retired after its final internal block; early MIDI note-off still uses the
existing generic ADSR release. This is a single-word asset, not a complete
upstream word-bank sequencer, and does not include TI ROM data.

The path-free `ROVE-LPC-WORD 1` hex payload is accepted only by the speech
engine and uses the existing author bank section. Presets V5 and
cartridges V6 (`mode speech-word`) serialize it separately from existing
FM and sample banks. Existing phoneme-only cartridges retain their
previous format and control behavior. With a word asset present, harmonics
maps to prosody, timbre to formant shift, morph to playback speed, and MIDI
note to pitch. The existing generic descriptor labels remain unchanged;
dedicated word-mode labels, multi-word banks and graphical import are
pending. Admission includes prepared word memory via the engine sizes
and the bounded control-plane asset reservation.

Added a Super Synth Plaits catalogue of all 24 registered source slots,
with ROVE starter presets for the three six-op slots. The selectable
workspace builder creates a separate ordinary Host containing one to
three independently prepared cartridge instances (duplicates allowed)
routed through the existing texture, morph and spectral effects. It
preserves the original Super Synth workspace and snapshot format.
Only the first layer is enabled for performance initially. The new
builder is a runtime API; the desktop selector, macros, and stream UI
for this workspace are not yet wired.

Added word decoder/playback, cartridge round-trip and slot/workspace
regression tests. No dependency or harness policy changes. Rust
compilation, formatting, Clippy, complete audition, allocation/timing,
and reference comparison remain unverified in this session.

### Custom wavetable and terrain assets

ROVE Wave Atlas now accepts 64 periodic signed 8-bit PCM waveforms, each
128 samples (8,192 bytes total). Preparation removes per-wave DC,
integrates each cycle into floating-point storage, and centers the
integral for the existing differentiated wavetable renderer. The user
bank replaces the fourth, permuted factory bank; the other three banks,
mirroring, three-dimensional interpolation and quantized AUX output
remain available. This is a ROVE PCM import format, not a byte-compatible
Plaits firmware wave upload protocol.

ROVE Wave Terrain accepts a row-major 64-by-64 signed 8-bit height map
(4,096 bytes), adding the ninth terrain to the existing interpolation
path. Both assets are immutable and shared across prepared voices using
control-plane Arc ownership. Resetting/reassigning a voice retains its
asset without cloning or dropping that ownership in the render callback.
Logical admission reserves one prepared asset per instrument, including
32,768 bytes of integrated wave data or 4,096 bytes of terrain data,
excluding allocator overhead.

Typed path-free hex payloads ROVE-WAVETABLE 1 and ROVE-TERRAIN 1 are
supported by the author bank section, preset V6 and cartridge V7
(mode wave-asset). Exact length, valid hex and engine identity are
checked; legacy cartridges retain existing version and factory behavior.
There is no WAV parser, image importer, graphical editor or arbitrary
file access in this path. Added regression coverage for type rejection,
canonical round trips, isolated audition, distinct custom sounds and host
partition independence. No changes to dependencies or harness policies.
Formatting, compilation, Clippy, allocation/timing and numerical parity
remain unverified in this session.

### External clock and sample-timed triggers

The transport now exposes a sample-timestamped MIDI realtime clock
observer for Start, Continue, Stop and 24-PPQN Clock. It estimates tempo
from accepted intervals (20–300 BPM), reports lock after three intervals,
preserves position on Continue, and reports missing clock rather than
inventing pulses. Its running flag records transport intent, not clock
presence. No physical MIDI device or wall-clock dependency is introduced.

The trusted runtime can deliver up to 64 sorted note events with
sample offsets and explicit destination IDs per preview block. It
validates event bounds, ordering, note fields and target capabilities
before rendering. Only destination processors are split at the event
boundaries; other processors, signal modulation and routing retain
their existing block cadence. Individual Plaits engines retain their
internal 12-frame DSP cadence where applicable, so the final synthesis
response can be internally quantized.

A bounded clock-route adapter maps divided clock pulses to note gates
on channel 3 (separate from the preview performance and Foundry buses).
Gate width is measured in samples; pending note-off crosses block
boundaries and completes even when the external clock disappears, as
long as contiguous blocks continue rendering. Stop releases the gate
immediately. Explicit cleanup is required before abandoning the route.
A route currently controls one target; multiple-target timed notes are
supported by the underlying host. External notes/clock and running
internal Foundry rhythm are mutually exclusive in this first slice.

Added tests for clock tempo, transport semantics, loss/relock,
transactional event rejection, gate division, block partitioning and
host target isolation. Physical MIDI/CV input, external clock slaving
of the internal sequencer, desktop controls and persistent route
configuration are not implemented by this batch. The Rust compiler
is not available in the execution environment; the unchanged full
quality harness and audio regressions remain to be run.

### LPC phrase sequencing

A phrase contains up to 16 ordered caller-owned LPC words, with a
configurable trailing gap of 0–32 nominal 25-ms frames per word
(the last gap must be zero). All words decode independently into the
existing 256-frame timeline; gaps consume the same frame budget.
This limits the nominal phrase to 6.4 seconds, before the existing
terminal fade and speed adjustment. Gap frames provide zero-energy
excitation, with the LPC filter's natural tail and interpolation.
No extra per-voice frame storage, dependency or callback allocation
is required by the design.

The bounded ROVE-LPC-PHRASE 1 asset uses a count byte, then one gap
byte and a little-endian 16-bit byte length for each LPC word, followed
by that word's data. Maximum encoded binary payload is 2048 bytes.
The runtime authoring helper accepts ordered word/gap pairs and
validates before canonical hex serialization. Cartridge V8
(mode speech-phrase) and preset V7 distinguish the new asset from
single-word cartridges and older preset versions. Playback uses the
existing MIDI-triggered speech player, pitch/formant/speed/prosody
controls and automatic completed voice retirement.

Added tests for ordering, capacity, malformed input, gap playback,
arbitrary blocks, version rejection, independent audition, and
allocation-free retrigger. These are committed tests, not measured
results. This is a fixed authored phrase, not a random-access speech
bank, graphical sequencer or text-to-speech system. Existing single
word and phoneme-only behavior is preserved by the format design.
Full build and qualification are still pending.

### External note sequencing and next-phase ramp slice

The existing eight-lane, 16-step note sequencer now accepts timestamped
24 PPQN MIDI realtime pulses. The shared tick scheduler evaluates 40
internal ticks per external pulse, so swing and gate edges quantize to
the next received pulse (no invented interpolation). Start resets the
pattern, Continue retains position, Stop releases held lanes; a one-second
missing-clock watchdog releases and requires explicit Start/Continue.
The host adapter routes lanes to explicit instruments on channels 4–11.
Physical MIDI ingress and combined internal percussion/external note
scheduling are not implemented by this adapter. Full build and tests
remain outstanding; no physical prototype is required for these software
checks.

Phase 1C has begun as a parallel source branch milestone, not a Phase 1B
acceptance declaration. The pinned Tides 2 ramp_generator.h,
ramp_shaper.h and poly_slope_generator.cc were inspected at eurorack
f4cfa7697095a28d292bff758beb51deb49b5a86. MIT notices retained.
The safe Rust control-range ramp core implements AD, AR and master-locked
loop phase recurrences, ratio updates on wrap, optional external ramp,
and skewed ramp shaping. Both original 21-by-4 ratio tables are preserved
as binary32 data. ROVE Quad Ramp release 1 exposes four unipolar CV ramp
outputs, a gate, rate modulation, width, ratio bank and mode. It is not
a complete Tides envelope or oscillator port: original LUT waveshaping,
folding, smoothness filtering, audio-range BLEP/BLAMP, all output modes
and clock acquisition remain to be migrated. Preview uses declared CV
ports rather than assuming every signal processor is an ADSR. Added
transport, host, DSP and cartridge tests; not executed here.
