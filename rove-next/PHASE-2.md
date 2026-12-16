# Phase 2 — Additional open DSP libraries

Initial Mutable Instruments family coverage is complete; Phase 1B and 1C
qualification remains open. This queue extends the existing migration
inventory, not an authorization to change dependencies or license terms.

## First batch: DaisySP and Soundpipe

Pinned source revisions:

- DaisySP: 2c72eaf9eac5fc0dca1919d65d606da907832618, MIT; inspect individual headers.
  Source/Effects/decimator.cpp and .h, wavefolder.cpp and .h, overdrive.cpp
  and .h; Source/Utility/samplehold.h and dsp.h. Copyright and license
  notices retained in rove-dsp/src/daisy.rs.
- Soundpipe: 3efb43bdabd0ed23b17c694292b5a79f1692a3ea, MIT root license;
  modules/samphold.c and modules/port.c. License retained in
  rove-dsp/src/soundpipe.rs. No Csound-derived modules imported.

Implemented six scalar primitives: decimator, wavefolder, overdrive,
sample/track hold, level-triggered hold, and half-time portamento.
DaisySP overdrive and hold have earlier Plaits/Soundpipe lineage and
are not claimed as six independently invented algorithms. New native
cartridges are Digital Texture (stereo effect) and Hold Lab (CV utility).
Explicit input validation, initialized state, host-side pole preparation,
finite sample boundaries, sample-counted control ramps, stereo routing and
wet/dry mixing are ROVE adaptations. No new dependencies, native FFI or
harness waivers. Tests are committed but not compiled or executed here.

## Migration order

| Batch | Family | Target | Qualification boundary |
|---|---|---|---|
| 2A | DaisySP core, Soundpipe, sndkit | drums, oscillators, filters, physical models, utility DSP | inspect file-level origins, reuse existing equivalents |
| 2B | Signalsmith DSP / Stretch | pitch, time stretch, FFT and resampling | offline reference renders, streaming latency and allocation |
| 2C | sfizz / SFZ | multisample, articulations, streaming | parser limits, bounded voice/media allocation, third-party notices |
| 2D | Phazerville / Kastle 2 / Plinky | modulation, lo-fi, polyphonic textures | file-level license and resource review |
| 2E | STK and remaining permissive candidates | acoustic instruments and effects | exact terms, asset provenance and reference tests |
| Review | GPL/LGPL/mixed-license projects | separate evaluation | owner-approved distribution strategy before incorporation |

Prioritize unique capabilities over duplicating existing algorithms. Every
source port needs pinned provenance, tests, independent instances, bounded
memory and CPU behavior, exact-revision build and simulator acceptance.
The registry and shared primitives should be used by Foundry, Super Synth,
Modular, the sampler, DJ and App Maker as appropriate. Physical hardware
is not a prerequisite for simulator functional testing.

## Second 2A batch: ladder filtering and clocked noise

DaisySP at 2c72eaf9eac5fc0dca1919d65d606da907832618,
Source/Filters/ladder.cpp and ladder.h: four cascaded nonlinear stages,
the original cutoff and Q polynomials, drive and passband compensation,
four interpolation steps per sample, and six LP/BP/HP responses at 12 and
24 dB/octave. The original source notice is retained. ROVE Ladder Lab
provides independent stereo states, six controls and a native cartridge.
A standalone C++ transcription of the pinned recurrence was compiled and
executed to generate eight impulse samples for each of the six modes.
The 48 reference samples are embedded in Rust regression tests, which
still require execution. This is not a full upstream build or parity pass.

sndkit at f85a5437de51a6f142e4e0c637e7b28aa770c11a:
dsp/bitnoise.org and dsp/chaosnoise.org. COPYING and LICENSE.MIT inspected;
MIT option selected for tangled code. Implemented the 24-bit sample
clock, 15-bit register bit-extraction sequence and two-state crackle
recurrence. Rate validation and a 64-unit chaos state escape guard are
explicit adaptations. The bitnoise port is not a cycle-accurate NES
emulator. Both primitives are reusable; cartridge integration is pending.

The Beads density range was reviewed: the manual dead zone restricts
the exponent to the valid shared pitch table range. Added a 1001-point
regression test rather than altering the working mapping.

Full Rust formatting, tests, Clippy, harness and simulator acceptance
remain open. No dependency or harness changes.


## Third 2A batch: modal percussion and clock recovery

Pinned sndkit revision f85a5437de51a6f142e4e0c637e7b28aa770c11a:
dsp/modalres.org and dsp/clkphs.org, with the MIT notice retained.
The modal resonator keeps the source one-sample-delayed excitation and
coefficient/recurrence equations. Its input, frequency and Q limits and
rounded-coefficient Jury stability check are ROVE safety boundaries.
Clock recovery adapts the source measured-period and spillover concepts
with exact sample counts, bounded correction, aligned wrap pulses and
a configurable clock-loss timeout. It is not exact source timing parity.

DaisySP revision 2c72eaf9eac5fc0dca1919d65d606da907832618:
Source/Noise/dust.h and Source/Effects/tremolo.cpp/.h. Added the Dust
probability/amplitude law (instance-owned random stream) and tremolo
gain law (caller-supplied bipolar oscillator). Dust retains Plaits lineage.

New native cartridges:
- Noise Percussion: eight bounded one-shot voices, each with three
  modal resonators; Dust, bit-extraction and chaotic noise exciters;
  note pitch, velocity, stereo spread, Q, body blend and timed retirement.
  This is an original ROVE combination, not a port of a specific drum.
- Clock Lens: external gate and reset inputs, phase, lock, wrap and
  normalized clock-rate outputs. Rate CV saturates at 100 Hz.

Independently executed standalone C/C++ transcriptions: all 48 prior
ladder reference samples reproduced; 24 new modal impulse samples
generated at 48 kHz (110/440/1760 Hz). Embedded reference and functional
regressions are not yet executed in Rust. Prior CI 49726461459 failed on
both platforms; job log retrieval again returned BlobNotFound.
No manifest, lockfile, workflow or harness modifications. Full Rust
formatting, compilation, Clippy, harness and simulator acceptance remain
open. Avoid duplicating DaisySP percussion kernels already represented
by our Plaits lineage without a documented capability or fidelity gain.
