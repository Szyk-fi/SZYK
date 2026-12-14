# Musical transport and sequencer foundation

The dependency-free rove-transport crate now provides a fixed eight-lane
step sequencer over its existing integer sample-position transport. This is
a timing/event generator, not a sound engine or a registered cartridge.

- Tempo: 20–300 BPM; sample rate 8–192 kHz; time advances only while playing.
- Musical resolution: 960 ticks/quarter note; sixteenth-note steps (240
  ticks), pattern length 1–16, looped indefinitely.
- Swing: odd global steps delayed 0–120 ticks (up to half a sixteenth);
  gate duration 1–120 ticks, so the following onset cannot overlap a gate.
- Each lane has its own MIDI key, velocity/probability per step and gate.
  Velocity zero disables a step, probability zero never triggers, 100 always
  triggers. Counter-based seeded probability is independent of buffer splits.
- Euclidean helper evenly distributes 0..length pulses and rotates the pattern.
- Fixed event capacity 512; at most 4096 input frames per call, bounded by
  sample-rate and tempo constraints. No allocation, locks, files or callbacks.
- Events carry lane, note, velocity or release, and exact offset within the
  rendered block. Off edges precede on edges at coincident offsets. Stop emits
  the remaining lane releases; start after stop restarts from zero. Tempo
  changes preserve the current musical position. Pattern edits require stop.
- Tests check absolute sample indices, block partition invariance, swing,
  tempo changes, release ordering, dense input, invalid settings and Euclidean
  counts/rotation.

The output has no destination or channel ownership yet. A host must explicitly
deliver these events at sample offsets, release all notes before replacing
routes, and arbitrate overlapping keys across sequencer/MIDI/pad sources.
The current persistent host is not connected to this crate; adding the
dependency requires separate owner review of Cargo manifests, lockfile and
dependency boundaries per AGENTS.md. Do not copy the clock into the runtime
or change protected files to evade that gate. Production tempo synchronization,
external MIDI clock, recording, pattern persistence, native editor and Foundry
DSP/parity are pending. Device scheduling jitter and callback cost remain
unmeasured.
