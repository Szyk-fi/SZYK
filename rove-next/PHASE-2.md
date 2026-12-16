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
