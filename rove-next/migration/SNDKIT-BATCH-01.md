# sndkit candidate implementation batch 01

Date: 2026-12-17. **Independent review and target qualification pending.**
Base ROVE Next commit: `0c5bafe685c8ff9fe659a21ab1e1e0de44201958`.

Eight upstream literate algorithm files at the pinned sndkit revision
`f85a5437de51a6f142e4e0c637e7b28aa770c11a` form this candidate native batch.
The `COPYING` and `LICENSE.MIT` blobs at that revision indicate the MIT option
for tangled output; the full MIT notice is retained in each new module.
The original file-level evidence is recorded below. This is not a blanket
license approval for all sndkit files, nor an approval of the local bulk queue.
The local queue and scanner reports are not available in this executor.

Source tree: https://github.com/PaulBatchelor/sndkit/tree/f85a5437de51a6f142e4e0c637e7b28aa770c11a

| Pinned source | Git blob SHA-1 | SHA-256 |
| --- | --- | --- |
| `COPYING` | `71d9dc5cea9ff1d1185ff0ab2c501b54430a0e00` | `65b9038d8d52f968cc523dcb5f94438379ab594c31eb961b7aeb11edbf5ff4a6` |
| `LICENSE.MIT` | `31941d60b0b655ed242e3e46dba5a3b3a015c63d` | `b91ac95c9a751f81ee019be0a0561b7d7608055502f8d337c3e17399db082144` |
| `dsp/bezier.org` | `d35484ec331ac23e8a4c985d3ef0d7e1920078f4` | `b5af60982b857b7e011cca8bec2f41ac26d1e659f7ed606b63002f5ec98599d1` |
| `dsp/biramp.org` | `aed597ab27714064d66abbbc13d0d0c1fed75c58` | `01c3446c53f4dffbdb0afa66909d53c4387b42dd9cd1060d7af0aa37b0b67a98` |
| `dsp/bitosc.org` | `deab67c972912ab784a1d80b59cc32c5cc484fb8` | `5d9e7feaedbd44e98a4bea45503c9e1b3ada49ac0d82bb2b106d2e0497391dc9` |
| `dsp/phasor.org` | `875ce95b28483904bd1d1136512ab904eecdf673` | `bf69f38670f5b1841ad88dc7674cfb4211423a5314f424b10066f49daa5b826e` |
| `dsp/shelf.org` | `5d306396a96d38b94ce8851424bb1df3154d08a0` | `709672baa7e240dc942eaaf8c885ddacb5a3838f066ee8e4f8b11c7169c161bc` |
| `dsp/sparse.org` | `04b7e8d6c91e4452fa9f23147b88139d8aa86e52` | `493b44f40d15b8e2a940b7da87dc25469532ca560a8d7dc59957c9d2d3f6accf` |
| `dsp/tsmp.org` | `b76e7e20398b7bf09ccade9ad53b74e412297986` | `f5a975ac8b3b2b2f594593cc6e505acc40982e662c105c9266fc860d9931fef9` |
| `dsp/valp1.org` | `0d726d4ed16d8eff1b91d1c7364d8601db66bad2` | `b2b084e17afb8a0a3c9463bb9d9f27db0e5eaca6c6aaa562bce8f40319a7e1f7` |

## Native capabilities and contracts

| Source | Native entry | Behavior and host adaptation |
| --- | --- | --- |
| phasor | `Phasor` | Signed cycles/sample in [-1,1]; output before advance, f64 phase, explicitly reject invalid reset and increment. |
| biramp | `biramp`, `LatchedBiramp`, `PhaseFlipper` | Source movable-peak ramp, wrap-latched peak, and alternating ramps; normalized values, first valid sample initializes latch. |
| bezier | `bezier` | Monotonic quadratic mapping; fixed 24-step search in place of cancellation-prone quadratic inversion. Control-rate recommended. |
| bitosc | `bit_oscillator` | Exact bit selection, widths 1–32, phase 1 selects final bit. Intentional aliasing; not a BLEP oscillator. |
| sparse | `SparseNoise` | Original 31-bit LCG recurrence, instance seed, probability per sample in [0,1], bipolar impulses. |
| tsmp | `TriggerSample` | Retriggerable forward linear interpolation, immutable borrowed table, last sample is an interpolation guard. Speed 0–16 samples/sample; negative rates rejected. |
| valp1 | `OnePole` | Source TPT low-pass recurrence (Zavalishin), prewarp on control plane using existing sine lookup, f64 state. |
| shelf | `low_shelf`, `high_shelf` | Source RBJ shelf coefficients prepared for existing stable biquad. Square-root linear gain 0.5–2, slope 0.1–1; lookup sine and bounded Newton sqrt. |

These are eleven exposed capabilities from eight source algorithms, not eleven
complete applications or licensed cartridges. Existing phase distortion,
soft clipping, trigger envelopes and random-line generators were deliberately
not re-imported. Source review should also check for equivalent internal
implementations not enumerated by the existing inventory.

## Evidence

- All eight source Git blob hashes match the pinned retrieved content.
- Inventory validator inspected 94 entries (83 previous plus 11 new), no findings.
- Independent Python equation checks confirmed 450 RBJ shelf coefficient cases
  against expected DC/Nyquist gain, strict stability and numerator bounds using
  ideal sine; sparse-noise reference at p=0.02 gave 1,995 impulses in 100,000
  samples. These are mathematical checks, not execution of the Rust kernels.
- Eight new Rust regression tests cover wrap, ramp variants, bit boundaries,
  curve behavior, RNG reference/density, interpolation, invalid controls,
  filter step response and shelf endpoint gains at several sample rates.
  They are **not executed in this executor** (Cargo/rustfmt and full checkout
  unavailable). Fast/full gates were attempted and could not start because
  the partial checkout lacks harness dependencies. CI must validate the exact
  commit before this batch is accepted.
- No new runtime dependency, manifest, lockfile, or harness policy edits.
- All entries remain unqualified. No adapter/catalog integration, listening
  tests, upstream bit-exact render comparison, or RK3588S2 timing measurement.

## Development work log

2026-12-17 ChatGPT: prepared the first actual native candidate batch, including
source pinning, notices, behavior contracts, inventory and tests. Published for
review only; no automated license or qualification approval.
