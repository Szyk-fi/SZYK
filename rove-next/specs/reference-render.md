# Offline reference audio and sample-peak protection

The offline fixture renders an original short chord and release tail through the reference synthesizer, timed MIDI/automation events, prepared graph and output protection processor. Render duration: one third of a second. Event times derive from sample rate.

Acceptance: identical stereo float samples across tested host block sizes on the same machine at 44.1/48/96 kHz; finite, nonzero signal; complete release to silence; valid PCM16 stereo WAVE export. Numerical reference comparisons are generated from the same implementation, not a legacy ROVE golden render. Future migration requires independent legacy fixtures and tolerances.

OutputGuard is a last-stage stereo sample-peak ceiling, not a true-peak, lookahead or mastering limiter. It zeros invalid pairs, preserves stereo balance when reducing peaks, flushes subnormals and counts limited/invalid frames. The explicit processor is included at the offline sink only; physical output wiring and hardware protection are not implemented. Do not treat clipping protection as a substitute for gain staging.

Run from the workspace:
    cargo run --release -p rove-audio --example reference_render -- reference.wav

The example refuses to overwrite an existing path. File writes, render allocations and metric calculations occur outside real-time processing.
