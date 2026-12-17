# sndkit phase, timing and source batch (candidate)

Source: [PaulBatchelor/sndkit](https://github.com/PaulBatchelor/sndkit/tree/f85a5437de51a6f142e4e0c637e7b28aa770c11a), exact revision `f85a5437de51a6f142e4e0c637e7b28aa770c11a`. All 13 selected committed blobs (nine literate algorithm files, four license/evidence files) were verified against their Git SHA-1 hashes before extracting code. COPYING states that the Org prose is CC0 unless specified and tangled code is dual-licensed MIT/Unlicense. The MIT option is selected and complete upstream notices are retained in the Rust modules. No alternative license was observed in the selected documents. ScanCode is unavailable, so no complete file-level audit or distribution clearance is claimed.

| Verified source | Git blob SHA-1 |
|---|---|
| `COPYING` | `a81680a134c6abf78cb6679233b15a00e7671179` |
| `LICENSE.MIT` | `31941d60b0b655ed242e3e46dba5a3b3a015c63d` |
| `LICENSE.CC0` | `0e259d42c996742e9e3cba14c677129b2c1b6311` |
| `UNLICENSE` | `fdddb29aa445bf3d6a5d843d6dd77e10a9f99657` |
| `dsp/biramp.org` | `aed597ab27714064d66abbbc13d0d0c1fed75c58` |
| `dsp/phsclk.org` | `4e12cc2a8f2996d857f2e08ec8366caa03c41c29` |
| `dsp/phasewarp.org` | `c951a55a33f576833119f58f652c41e0988dec90` |
| `dsp/bitosc.org` | `deab67c972912ab784a1d80b59cc32c5cc484fb8` |
| `dsp/sparse.org` | `04b7e8d6c91e4452fa9f23147b88139d8aa86e52` |
| `dsp/bezier.org` | `d35484ec331ac23e8a4c985d3ef0d7e1920078f4` |
| `dsp/tsmp.org` | `b76e7e20398b7bf09ccade9ad53b74e412297986` |
| `dsp/clkphs.org` | `2c507a38eb47f97ac0608b491973aa6c31cc41ef` |
| `dsp/rephasor.org` | `bb6e31160c2ecf907b6dd3b5758867a015c3c067` |

## Capability and resource contract

| Processor | Controls and processing | Adaptations |
|---|---|---|
| biramp | phase, peak position 0–1 | Original extreme position outputs and triangular shape. |
| LatchedBiramp | phase, peak position 0–1 | Explicit uninitialized state, first-sample/wrap latch. |
| AlternatingRamp | phase 0–1 | Boolean direction instead of integer bitwise complement. |
| phase_warp | phase 0–1, warp ±1 | Source piecewise mapping including its discontinuous extreme corner (phase=1 and warp=1 returns 0). |
| PhaseClock | phase 0–1, subdivisions 1–128 | Integer subdivisions only; at most one pulse per call, no interpolation or reverse phase semantics. |
| ClockPhase | discrete boolean pulses | Deliberate hard-reset variant of clkphs: two pulses to acquire exact period, no spillover correction, late pulses hold at 1, consecutive pulses safe, saturating u32 counter. Not source-identical. |
| Rephasor | input phase 0–1, scale 1/16–16 | Source correction recurrence or no-sync selected at construction, bounded scale, explicit invalid control rejection. |
| bit_oscillator | 1–32 packed bits, phase 0–1 | Unsigned shifts eliminate original signed-shift issue at bit 31. |
| SparseImpulse | probability 0–1 per sample; caller sets density / sample rate | Per-instance 31-bit LCG matching original bipolar impulse stream, retains f32 probability rounding. |
| TriggeredSample | 2–16,777,216 immutable borrowed samples ±16; forward rate 0–16 samples/sample | Explicit inactivity, trigger restarts, zero rate holds, original isolated final endpoint is silent; no reverse playback. |
| BezierMap | control point x/y 0–1; input x 0–1 | 257-point prepared lookup (1,028 bytes), bounded 32-step monotone bisection per interior knot, linear interpolation per sample; approximate between knots, especially near vertical endpoint tangents. |

All sample APIs avoid allocation, locks, I/O, unsafe and new dependencies. Invalid controls reject before state mutation. Bezier preparation and sample buffer validation are control-thread operations. DSP primitives only; no cartridge IDs, editor wiring, protected policy or harness changes. All 11 inventory rows remain **unqualified**.

## Reference evidence

Use an external, exact upstream checkout or a verified selected snapshot of the above Org files. The helper implements only the reviewed named C/H block subset; it does not run upstream scripts or import upstream code.

```sh
S=/path/to/verified/sndkit
T=/tmp/rove-sndkit-tangled
python3 tools/accelerator_lab/sndkit_tangle.py "$T" \
  "$S"/dsp/{biramp,phsclk,phasewarp,bitosc,sparse,bezier,tsmp,clkphs,rephasor}.org
gcc -std=c99 -O2 -Wall -Wextra -Werror -I"$T" \
  tools/accelerator_lab/sndkit_reference.c "$T"/*.c -lm -o /tmp/sndkit_reference
/tmp/sndkit_reference > /tmp/sndkit_reference.csv
python3 tools/accelerator_lab/sndkit_reference_model.py /tmp/sndkit_reference.csv
```

The 18 extracted C/H files compiled using GCC, without warnings, and rendered 32 rows of 12 outputs. The independent Python recurrence model checked all 384 scalar outputs with maximum absolute error 5.01e-8 (tolerance 2e-6). This is not a compiled Rust comparison. The Rust golden-vector test embeds the f32 bit patterns from the renderer, checks the same 384 values at tolerance 2e-6, and adds reset/invalid-control tests and independent exact-period clock assertions. The reference clock-phase source compiled but its spillover behavior is intentionally not included in parity comparisons. The C bit test uses width 31 to avoid the original signed-shift issue; Rust tests additionally cover bit 31. Bezier reference inputs are exact table knots; between-knot accuracy still needs characterization.

The new offline extractor was used to generate the C/H files in a clean selected-source Git snapshot, then the existing `dsp_intake.py` inventoried 21 records (18 tangled C/H files and three recognized license records, all pending review; UNLICENSE and original Org blobs were separately SHA-1 verified). This synthetic evidence checkout is not the original upstream commit. `dsp_audit.py` could not start ScanCode.

## Validation status

- Inventory: PASS with 122 entries, zero findings in the combined local scratch tree; isolated branch includes only the 11 new rows above the 83-entry pinned base.
- Accelerator Python unit suites: all nine passed. Code-generation and full diagnostics cannot complete in this partial checkout.
- Protected harness: policy tests and source-size/zero-suppression ratchet pass. Both fast and full terminate at missing Cargo. The diagnostic runner also observes missing workspace manifests / Git metadata and unavailable Rust compiler.
- Rust formatting, tests, Clippy, dependency boundary, complete license audit, independent audio evaluation, realtime and RK3588S2 performance remain pending. No qualification or merge.
