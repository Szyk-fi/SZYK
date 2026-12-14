# Shared modulation contract

Fixed-capacity matrix: source signals in [-1,1], destination base values in [0,1], signed route depths in [-1,1]. Sum all contributions in f64 and clamp once, in normalized parameter space. Invalid sources are neutral; invalid bases become zero. Unique source/destination pairs, explicit overflow rejection, no allocation. Route configuration is control-side. The pure DSP API can run at audio rate; global graph modulation routing and UI integration are not yet present.

LFO: triangle, saw, square and deterministic seeded sample-and-hold; phase-continuous rate updates, explicit reset, random values update once per cycle. Rate in cycles per sample. Host tempo conversion is separate. LFO saw and square are intentionally not band-limited audio oscillators. Tests verify phase timing, route sums, signed depths, saturation, invalid values and repeatable random sequences.
