# Stereo feedback delay

Two independent preallocated delay lines with linear fractional-sample interpolation. Fixed maximum two seconds per channel; 8–192 kHz preparation range. Parameters: time 1–2000 ms, signed feedback -0.95..0.95, wet/dry mix 0..1. Changes ramp over 10 ms; moving delay time can produce audible pitch shifts. No ping-pong, tempo lock, all-pass interpolation or click-free tap crossfade yet.

Memory is allocated and initialized only during preparation. Pure DSP takes a borrowed storage slice and validates bounds. Feedback is below unity; this is not a limiter. Test analytic impulse timing, interpolation, independent channels, partition invariance and zero Rust allocator activity during parameter updates and rendering.
