# Stereo feedback delay network

Four non-modulated delay lines, nominal 29.7/37.1/41.1/43.7 ms, normalized Hadamard feedback mixing and first-order damping. Control-side preparation computes each gain from 10^(-3*delay_seconds/decay_seconds). Decay setting 0.1–10 seconds is a nominal undamped RT60 target, not a measured room decay. Damping 0–0.95, wet/dry mix 0–1 with 10 ms smoothing. Fixed stereo injection and output vectors; no early-reflection model, pre-delay, modulation, freeze, convolution or live room-size/decay automation. Four lines are a starting point for a more diffuse reverb, not a claim of flagship reverb quality.

All memory is allocated during prepare; Fdn accepts borrowed slices and checks read positions before changing state. Test initial arrival, stereo response, tail energy reduction, partition invariance at 44.1/48/96 kHz, invalid settings and Rust allocator activity. Audible quality and target timing must be measured independently.
