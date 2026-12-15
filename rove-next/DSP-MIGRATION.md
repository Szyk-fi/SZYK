# Shared DSP migration ledger

The simulator is the functional qualification target. Physical measurements are
separate from software acceptance. A similar algorithm is not an upstream port.

## Verified source declarations

| Family | Pinned source | Existing implementation | Remaining evidence |
| --- | --- | --- | --- |
| stmlib | e3bd7c9cc00e4364166f9905c0509b6ffd0535ec | Random, gate, hysteresis, BLEP, interpolation; utility, pitch LUT, DC blocker, OnePole, SVF subsets | Independent C++ vectors and remaining primitive inventory |
| Plaits | eurorack f4cfa769 | Variable-shape oscillator audio subset | Complete engine inventory, auxiliary outputs, controls and reference renders |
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
