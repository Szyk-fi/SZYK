# Large DSP expansion: DaisySP, Soundpipe and sndkit (candidate)

21 separately inventoried DSP capabilities. No runtime registration, cartridge IDs, new dependencies, protected gates, policy changes or merge.

## Source and licensing evidence

Pinned source revisions:

- [DaisySP](https://github.com/daisyaudio/DaisySP/tree/2c72eaf9eac5fc0dca1919d65d606da907832618) `2c72eaf9eac5fc0dca1919d65d606da907832618`.
- [Soundpipe](https://github.com/PaulBatchelor/Soundpipe/tree/3efb43bdabd0ed23b17c694292b5a79f1692a3ea) `3efb43bdabd0ed23b17c694292b5a79f1692a3ea`.
- [sndkit](https://github.com/PaulBatchelor/sndkit/tree/f85a5437de51a6f142e4e0c637e7b28aa770c11a) `f85a5437de51a6f142e4e0c637e7b28aa770c11a`.

43 selected upstream source/header/license blobs were retrieved at these revisions and independently verified using their Git SHA-1 hashes. Root MIT notices and source attributions inspected and retained in parent and/or new module headers. sndkit's COPYING distinguishes CC0 Org prose from dual MIT/Unlicense tangled C; MIT chosen. DaisySP Wavefolder credits Nick Donaldson, limiter credits Emilie Gillet, AdEnv credits shensley and tremolo credits Ben Sergentanis and Christian Floisand's explanatory article. The tremolo adaptation uses the basic amplitude-modulation law; no article prose or other assets imported. sndkit's GEN text parser (credited to Soundpipe) and all upstream allocation/string/file code are not imported. Soundpipe nonselected Csound/Protrekkr-derived modules remain excluded, as do DaisySP ports of algorithms already present under Plaits. No complete file-level license scan/distribution clearance is claimed.

| Repository | Original pinned file | Git blob SHA-1 |
|---|---|---|
| DaisySP | `LICENSE` | `3b4906d065588b76428767ee806cea9b00dbe160` |
| DaisySP | `Source/Utility/dsp.h` | `619abdb5014b3b167f27457ab635608a0bd2a6a9` |
| DaisySP | `Source/Synthesis/oscillator.h` | `469d09a077090aa35011cca4df971fd82dc5a71b` |
| DaisySP | `Source/Synthesis/oscillator.cpp` | `42c098e2feb63406c062f187fe8195df5c0196bc` |
| DaisySP | `Source/Effects/decimator.h` | `ed556296bfe40c5859fb4012d16101c30b4d035a` |
| DaisySP | `Source/Effects/decimator.cpp` | `1713eac23664ca76bc945c8138e82ec3055e0b4b` |
| DaisySP | `Source/Effects/wavefolder.h` | `287f6d91a8950cf81ba29a04f6e388f904fa4e6f` |
| DaisySP | `Source/Effects/wavefolder.cpp` | `8d0704d3074edae7e20749ce5334eef2f817c396` |
| DaisySP | `Source/Effects/tremolo.h` | `1cac156039d98e461c36baddaf60ea47a38115e6` |
| DaisySP | `Source/Effects/tremolo.cpp` | `7fbe00a8447e44704a7935a4be18ec685d8be76d` |
| DaisySP | `Source/Dynamics/limiter.h` | `2c539d579fde8fd8d596b1bbd2dfa38b554960cc` |
| DaisySP | `Source/Dynamics/limiter.cpp` | `e5bb6fe2871fa3fea8b3c961ae96f98729408dbc` |
| DaisySP | `Source/Control/adenv.h` | `fb115ae63c97aab3b45aaecca6ea1858d082cdd7` |
| DaisySP | `Source/Control/adenv.cpp` | `4e9568b75f8e5aef60f11ccdb0bdf7015e3f949b` |
| DaisySP | `Source/Utility/dcblock.h` | `184173bba088c6669c5ff0b7dd11c2bdd6f6dca9` |
| sndkit | `COPYING` | `a81680a134c6abf78cb6679233b15a00e7671179` |
| sndkit | `LICENSE.MIT` | `31941d60b0b655ed242e3e46dba5a3b3a015c63d` |
| sndkit | `LICENSE.CC0` | `0e259d42c996742e9e3cba14c677129b2c1b6311` |
| sndkit | `UNLICENSE` | `fdddb29aa445bf3d6a5d843d6dd77e10a9f99657` |
| sndkit | `dsp/gen.org` | `3f0b7af19b4d63b63925c29fe7670ccc1b1b8553` |
| sndkit | `dsp/swell.org` | `11340d101af4b9e25ce0aa2b4d1c225a199fb6e2` |
| sndkit | `dsp/shelf.org` | `5d306396a96d38b94ce8851424bb1df3154d08a0` |
| sndkit | `dsp/envar.org` | `7702b78751cbc097fa5d9755c5b7647872fc6518` |
| sndkit | `dsp/vowshape.org` | `169c49b39f50547ec102cb14187223b8a08c6621` |
| Soundpipe | `LICENSE` | `15064810a4fac004810f579adf27579bfccc0a89` |
| Soundpipe | `modules/panst.c` | `a9eee6c653ca7cbfaa63daa9b5a93983401a00a0` |
| Soundpipe | `modules/reverse.c` | `52c82f8ba892dfc133a0a961a4604542feb9f0fb` |
| Soundpipe | `modules/oscmorph.c` | `9681179af0cf22c65c523454765fef78905806c2` |
| Soundpipe | `modules/tblrec.c` | `17039673377ed90143e14314c5ec6c1c9df7d5da` |
| Soundpipe | `modules/slice.c` | `67ff6bbc0b96cb969668a84a6b1d0e1ad0e0f4d0` |
| Soundpipe | `modules/rpt.c` | `27f0c28d6ecb39f51aec449f45c833a6f254219c` |
| Soundpipe | `modules/smoothdelay.c` | `3a01b88b501e365cba1031a9f079c5a2eeeba489` |
| Soundpipe | `modules/saturator.c` | `f432bbb2dc2d61567b3ad5a45c17135ed89a8529` |
| Soundpipe | `h/base.h` | `7e772c713fff2f95fdb35f82a913a0fe78b62d87` |
| Soundpipe | `h/ftbl.h` | `face93645340b3ed88e184470dfd968818e4dd9a` |
| Soundpipe | `h/panst.h` | `0a31638af5f171be966162ccfb1efbfdc71952be` |
| Soundpipe | `h/reverse.h` | `31b1f6fbbfce946beccda1df7175eadcf050acf1` |
| Soundpipe | `h/oscmorph.h` | `f7566ffcc6bd2b19b6fac9bfe5a65242f8540f53` |
| Soundpipe | `h/tblrec.h` | `d02a30bd5627d2c2702ba67df6a505cf307102d3` |
| Soundpipe | `h/slice.h` | `7a8126becf8fa60b8ad62f20c09469d4937ea4d6` |
| Soundpipe | `h/rpt.h` | `2f70953e5ec0c91c45526cf356ea510d9d0c3768` |
| Soundpipe | `h/smoothdelay.h` | `ba8ab47c0dcd2e7fceb12cdd6bd751c761a61a5c` |
| Soundpipe | `h/saturator.h` | `275925463b3d280f7469dc8aabe8c2f28ac56dd3` |

## Capability and resource contract

| Processor | Scope and deliberate differences |
|---|---|
| Decimator | Source stepped hold, 0–16 fixed bits removed or smooth mode; normalized audio; safe signed arithmetic (no C signed-left-shift UB). |
| wavefold | Source offset and signed gain piecewise folding; input/offset ±16, gain ±32; non-bandlimited. |
| SoftPeakLimiter | Source asymmetric peak tracker and rational soft limit; normalized input, gain 0–16, no lookahead or brickwall guarantee. |
| Tremolo | Source complementary dry/LFO law; sine via existing LUT, triangle/saw/ramp/square, 0–0.25 cycles/sample. Non-bandlimited shapes. |
| CurvedAd | Prepared sndkit exponential map, exact sample-count attack/decay, continuous retrigger; explicit zero-duration handling and normalized envelope. Not exact DaisySP AdEnv recurrence. |
| ReverseBuffer | Source mirrored read/write ring with even 2–2,097,152-sample caller buffer, initialized off callback. |
| BeatRepeat | Capture one period, repeat it 0–128 times, return to dry; explicit bounded period and no reconfiguration midcycle. Source timing/count handling adapted. |
| SmoothDelay | Two integer taps in a single continuous ring, one feedback path and crossfade; changes rejected during transition. Source used two independent delay buffers. |
| SlicePlayer | Strictly increasing typed markers with bounded borrowed audio, trigger and one-shot playback. Source integer table indices replaced with checked indices. |
| TableRecorder | Toggle loop capture; logical validity reset rather than callback memset; chronological two-slice readback; stale tail not exposed. |
| MorphBank | Equal-width immutable user tables, 2–256 tables, 2–65,536 samples/table; linear interpolation of phase and morph; normalized signed increment. Source fixed-point phase replaced by f64. |
| OversampledSaturator | Source 8x coefficients, 6 up/6 down sections and 2 DC blockers; corrected output cascade. Original C writes every down section from same input, rather than chaining; not exact source parity. Significant processing cost: 112 biquad ticks per host sample. |
| StereoPan | Prepared linear, equal-power and square-root stereo balance. Square-root orientation corrected to agree with the other laws; alternate inconsistent fourth source law omitted. |
| Swell | Direction-based smoothing with inertia on prepared pole, not original time-domain inertia; no sample exponentiation. |
| GateAr | Source directional crossing at 0.5, tracks analog gate value; prepared attack/release poles in [0,1). |
| shelf_coefficients | Source low/high shelf coefficient preparation using ROVE sine and semitone LUTs, slope 0.25–1 and gain ±24 dB; shared Jury and coefficient bounds may reject combinations. |
| sine_table | Caller-owned, periodic 1–65,536-sample table, shared sine LUT. |
| saw_table | Same storage, naive ramp without duplicated endpoint. |
| harmonic_table | Caller-owned positive-harmonic synthesis, 1–128 harmonics, optional sum normalization, overwrites output instead of adding, rejects zero normalized sum. |
| line_table | Typed full-span increasing breakpoints; source interval endpoint convention preserved; one-sample intervals hold first point. |
| tract_regions | Distinct eight-region vocal diameter map, 18–4096 sections; positive diameters bounded 0.1–4; final region absorbs rounding remainder. |

All sample processing is bounded, no callback allocation, locks, I/O, unsafe or bulk buffer initialization. Buffer validation, table generation, coefficient creation and initial fills must be performed on the control/offline thread. No performance/deadline claim for the 8x saturator or maximum-size buffers.

## Reproducible reference evidence

Use independently verified external source trees. `T` must not exist yet; `B` is an external build directory. The reviewed named-block extractor is identical to the one staged in PR #41. The offline Soundpipe shim exposes only pinned header declarations and provides the minimal allocation ABI for the C reference tool; it does not substitute a ROVE implementation.

```sh
S=/path/to/verified/Soundpipe
D=/path/to/verified/DaisySP/Source
K=/path/to/verified/sndkit
T=/tmp/rove-expansion-tangled
B=/tmp/rove-expansion-build
mkdir -p "$B"
python3 tools/accelerator_lab/sndkit_tangle.py "$T" \
    "$K"/dsp/{envar,shelf,gen,vowshape,swell}.org
cp tools/accelerator_lab/expansion_soundpipe_header.h "$B/soundpipe.h"
gcc -std=c99 -O2 -Wall -I"$B" -I"$S/h" -I"$T" \
    tools/accelerator_lab/expansion_reference.c \
    "$S"/modules/{reverse,slice,oscmorph,panst,rpt,smoothdelay,tblrec,saturator}.c \
    "$T"/{envar,shelf,gen,vowshape,swell}.c -lm -o "$B/reference"
"$B/reference" > "$B/reference.csv"
g++ -std=c++17 -O2 -Wall -I"$D" -I"$D/Effects" -I"$D/Dynamics" \
    -I"$D/Synthesis" -I"$D/Utility" -I"$D/Control" \
    tools/accelerator_lab/expansion_daisy_reference.cpp \
    "$D"/Effects/{decimator,wavefolder,tremolo}.cpp \
    "$D"/Dynamics/limiter.cpp "$D"/Synthesis/oscillator.cpp "$D"/Control/adenv.cpp \
    -o "$B/daisy_reference"
"$B/daisy_reference" > "$B/daisy.csv"
cp crates/rove-dsp/src/plaits/sine/table/sine_data.rs "$B/"
cp crates/rove-dsp/src/stmlib/units/{high_data,low_data}.rs "$B/"
python3 tools/accelerator_lab/expansion_reference_model.py \
    "$B/reference.csv" "$B/daisy.csv" --lut-dir "$B"
```

Actual GCC/G++ reference compilation and execution completed. Native C 32 × 13 and C++ 32 × 4 values = 544 scalar comparisons against independent Python equations, maximum absolute error 2.502e-7 (tolerance 1e-5). The independent model additionally checked the actual verified ROVE sine/pitch LUT shelf coefficient approximation (max errors 0.0001685 low and 0.0004637 high), and exercised the corrected 8x cascade at 8, 48, 192 kHz for 1024 alternating extreme inputs each (peak 0.985419 or less). This is not a proof of stability or a compiled Rust test. Rust golden tests embed 544 native output bit patterns with 2e-5 tolerance, relaxed to 0.002 for the shared-LUT shelf. Additional tests cover sample-count contracts, circular chronology, invalid controls and corrected cascade resets. Deliberately adapted algorithms (beat repeat, recording, delay retune, saturator, swell and curved AD) have contract tests instead of a source-identical golden assertion. No compiled Rust result is available.

## Accelerator and gate status

- Existing `dsp_intake.py` inventoried 19 Soundpipe, 15 DaisySP and 13 sndkit source/license entries (47 pending). The sndkit snapshot includes 10 extracted C/H files, three recognized license records, and original Org/UNLICENSE blobs separately SHA-1 verified. These are isolated synthetic Git evidence snapshots, not the original upstream commits. 
- ScanCode not installed. All nine accelerator Python test suites and inventory, shared policy tests and source-size/zero-suppression ratchet pass. Local combined inventory: 143 entries, zero findings; isolated draft inventory: 104 entries (83 pinned baseline + 21).
- The unchanged mandatory fast and full gates were attempted and could not start Cargo. The diagnostic runner also observes missing workspace manifests/Git metadata. Compilation, formatting, strict Clippy, dependency boundary, complete license audit, realtime performance and actual audio/runtime behavior all remain pending. The prior base and three draft branches have failing CI; job logs could not be retrieved. No qualification or merge.
