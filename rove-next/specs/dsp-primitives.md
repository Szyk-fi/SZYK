# Shared DSP primitives

No new dependency, no allocation, locks, I/O, unchecked indexing, or callback transcendental functions. Existing reference synth remains unchanged for migration comparisons.

- Oscillator: normalized phase in [0,1), frequency increment [0,0.5). Saw and pulse use PolyBLEP edge correction (alias reduction, not ideal band-limiting). Pulse width 5–95%; triangle remains uncorrected. Frequency changes preserve phase; phase reset is explicit. Test coherent phase wrapping, rejected invalid values, output bounds, and nonharmonic DFT energy relative to a naive saw.
- ADSR: linear integer-sample durations and sustain in [0,1]. Nonzero stages emit the endpoint on the last sample; zero-duration stages transition immediately. Retrigger from the current level; repeated note-off during release is idempotent. Verify exact stage durations, zero stages and retrigger.
- State variable filter: topology-preserving transform, simultaneous low/band/high outputs, g = tan(pi*cutoff/sample_rate), damping = 1/Q. The control plane computes coefficients, with g in [1e-6,32], damping [0.1,4]. Retain integrator state on coefficient changes; smooth changes externally. Invalid input is sanitized, and tiny state is flushed. Test analytic impulse samples, DC response and extremes at 44.1/48/96 kHz.

The tests are numerical contracts, not an assertion of professional audio quality or measured RK3588S2 CPU budget. Audio-rate modulation of coefficients, oscillator sync, band-limited triangle, oversampling and hardware evaluation are future work.
