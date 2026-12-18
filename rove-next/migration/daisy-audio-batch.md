# DaisySP audio and synthesis batch (candidate)

Source: [daisyaudio/DaisySP](https://github.com/daisyaudio/DaisySP/tree/2c72eaf9eac5fc0dca1919d65d606da907832618); exact commit `2c72eaf9eac5fc0dca1919d65d606da907832618`. All 18 selected committed source/license blobs were retrieved and independently verified against their Git SHA-1 hashes. The local external evidence checkout was a selected-file snapshot, not an original upstream Git clone. The accelerator intake inventories all 18 as unreviewed. Root MIT notice and source-specific attributions were inspected; original notices are retained in the DaisySP parent module and new source headers. ScanCode is unavailable here, so no complete file-level license audit or distribution clearance is claimed. WhiteNoise was excluded because its header expresses uncertain inherited provenance.

| Verified source | Git blob SHA-1 |
|---|---|
| `LICENSE` | `3b4906d065588b76428767ee806cea9b00dbe160` |
| `Source/Utility/dsp.h` | `619abdb5014b3b167f27457ab635608a0bd2a6a9` |
| `Source/Synthesis/formantosc.cpp` | `28af21049e185665031560f381cbbb28d0db2bd8` |
| `Source/Synthesis/formantosc.h` | `33fda866e3833d4df6d57afb69d0e0c45552f05d` |
| `Source/Synthesis/vosim.cpp` | `9503b25c51d78d4bb56a9579415da653d9799075` |
| `Source/Synthesis/vosim.h` | `0173d884ccf60864f356642ff9b2f5d3b4885763` |
| `Source/Noise/fractal_noise.h` | `0d4ff9bd7c3454a44cd26a43b65db8c9bd420812` |
| `Source/Noise/clockednoise.h` | `e64c9a9f0f01615680a6c5ff4a938894d317d6d4` |
| `Source/Noise/clockednoise.cpp` | `d626be9f898adc8fe44d42d6f5096f8697c68b99` |
| `Source/Effects/sampleratereducer.cpp` | `2681368df20ad14b3cbe5f001d99e4552de095eb` |
| `Source/Effects/sampleratereducer.h` | `735672bd7ba93ace5441d9dbf9b179487b89c70c` |
| `Source/Dynamics/crossfade.cpp` | `5beffc972483ea2e24268e9b073971b680a6a32f` |
| `Source/Dynamics/crossfade.h` | `3672b78a33d08a39a845cf74a52a3bdb7604a60f` |
| `Source/Filters/fir.h` | `1d33fee2854f957dbb93c02392ec4cd87f251f12` |
| `Source/Filters/soap.cpp` | `ea95289c51869176a35dc1d8cc3026d943414e83` |
| `Source/Filters/soap.h` | `3d4b4b619d4892cd4c488d85a1e256317f56e358` |
| `Source/Effects/autowah.cpp` | `42e5193284ec0bec8e7c0d92b1e52a83905856a4` |
| `Source/Effects/autowah.h` | `580a725d12a7106b089500f0ede29c802f035c9f` |

Utility/dsp.h and the clocked-noise sources are reference dependencies only. No upstream headers, build scripts, native libraries or code paths containing external or architecture-specific unsafe implementations are redistributed or imported. The existing pinned Rust Plaits ClockedNoise is reused.

## Capability and resource contract

| Processor | Controls and processing | Intentional adaptation |
|---|---|---|
| FormantOscillator | carrier/formant 0–0.25 cycles/sample, signed phase shift ±1; sample | Shared LUT sine and BLEP; positive frequencies only, initialized phase-shift state. |
| VosimOscillator | carrier/2 formants 0–0.25 cycles/sample, shape ±1; sample | Shared sine LUT, no reverse sync. |
| FractalNoise | 1–8 clocked octaves, base rate 0–1 cycles/sample, color 0–1; sample | Reuses existing Plaits clocked-noise with per-instance seeded streams, octave saturation; original unnormalized half-gain/geometric sum, no libc RNG. |
| SampleRateReducer | rate ratio 0–1; sample | Fractional hold with original BLEP correction; explicit invalid control rejection, ±16 finite input guard. Ratio 1 is not a bypass. |
| FadeLaw | linear, constant power, logarithmic, quadratic; gain pair | Shared sine and pitch LUT. Source log endpoint 1e-6; correlated constant-power inputs may sum above unity. |
| SoapFilter | center and bandwidth 0.00001–0.25 cycles/sample; dual outputs | Shared Biquad and LUT trigonometry, control-prepared stable coefficients, source 0.99 bandreject factor; ±16 finite input guard. |
| DirectFir | 1–1024 immutable immediate-first taps, same-length caller-owned history | Bounded circular direct convolution; f64 accumulate, ±16 input/coefficient guard. No FFT, zero block latency, O(taps) per sample. |
| AutoWah | 8–192 kHz; amount, wet, level 0–1 | Preserves source envelope, swept coefficients and additive dry law; LUT math, f64 state, bounded normalized input/output and reset on extreme resonator state. |

Explicit invalid controls reject before state mutation where parameters are supplied to tick. Each processor has its own state (or no state); no new runtime dependencies, callback allocation, locks, I/O, cartridge IDs, or protected harness changes. DSP API only, not a fully ported DaisySP library or qualified ROVE app.

## Independent upstream reference evidence

Compile the reviewed exact pinned source outside the project. From `rove-next`, set S to the upstream DaisySP Source directory:

```sh
S=/path/to/pinned/DaisySP/Source
g++ -std=c++17 -O2 -Wall \
  -I"$S/Utility" -I"$S/Synthesis" -I"$S/Effects" \
  -I"$S/Dynamics" -I"$S/Filters" -I"$S/Noise" \
  tools/accelerator_lab/daisy_reference.cpp \
  "$S/Synthesis/formantosc.cpp" "$S/Synthesis/vosim.cpp" \
  "$S/Effects/sampleratereducer.cpp" "$S/Dynamics/crossfade.cpp" \
  "$S/Filters/soap.cpp" "$S/Effects/autowah.cpp" \
  -o /tmp/daisy_reference
/tmp/daisy_reference > /tmp/daisy_reference.csv
python3 tools/accelerator_lab/daisy_reference_model.py /tmp/daisy_reference.csv
```

The original C++ renderer compiled and executed successfully with GCC 14 in this executor. The independent Python recurrence model used the actual existing ROVE pinned sine and pitch tables, checked 24 sample rows for six outputs, 20 fade gain pairs, and nine wah step samples (193 scalar comparisons). Maximum absolute differences:

| Output | Max absolute error | Rust fixture tolerance |
|---|---:|---:|
| Formant oscillator | 3.28e-7 | 2e-4 |
| VOSIM | 2.62e-7 | 2e-4 |
| BLEP reducer | 2.04e-8 | 2e-6 |
| SOAP bandpass | 6.60e-6 | 5e-4 |
| SOAP bandreject | 6.54e-6 | 5e-4 |
| Direct FIR impulse | 0 | 2e-6 |
| Fade gains | 3.97e-6 | 2e-4 |
| AutoWah | 1.53e-6 | 2e-3 |

The exact binary32 upstream outputs are included in reference_tests.rs. The independent model does **not** execute or prove the Rust implementation. FractalNoise uses a different deterministic random stream and has no compiled upstream numerical parity claim. Ten Rust tests include three upstream-vector comparisons; not executed here. Sound-quality, timing, allocation instrumentation, and broader multirate reference tests remain pending.

## Gate status

The accelerator script passed its 41 Python unit tests, catalogue checks, local inventory audit and size/zero-suppression ratchet. The full pipeline and unchanged fast/full harness were attempted but cannot compile on this partial executor (no Rust compiler, rustfmt, Cargo manifests or Git metadata). ScanCode failed to start. The target Git branch was already failing CI; draft branch required until exact-revision build/test, strict Clippy and licensing evidence are available.
