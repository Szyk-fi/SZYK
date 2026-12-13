# Reference instrument and MIDI event contract

Purpose: demonstrate a playable, deterministic SDK processor, not replace any existing ROVE instrument.

- 16 fixed voices, no allocations in note processing or rendering.
- MIDI 1.0 complete three-byte note-on/off and CC123; 16 channels, 128 note numbers. Velocity zero maps to note-off. Other MIDI messages and streaming parser/device I/O are not included.
- Sorted mixed note and parameter events take effect at exact offsets in a host-supplied block, max 256 events. Equal offsets preserve input order. Invalid schedules silence the block without advancing DSP.
- Repeated notes on the same channel/key retrigger one voice. Prefer a free voice, then oldest released, then oldest held. Stolen note-offs are idempotent. No sustain pedal, pitch bend, MPE, note IDs, or click-free stealing yet.
- Equal temperament A4=440 Hz. Basic triangle oscillator, not band-limited. Attack 5 ms, release 50 ms, velocity-linear level, fixed 16-voice normalization, 5 ms gain smoothing.
- Test acceptance: signal is finite and nonzero for held notes; exact partition invariance on the same machine at 44.1/48/96 kHz; channel isolation, deterministic stealing and release, invalid note rejection, no Rust allocator activity in tested note/render operations.
- Output limiter, pitch/frequency analysis, alias measurements and audio-device host remain separate work.
