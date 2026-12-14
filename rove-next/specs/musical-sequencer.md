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

## Foundry generative rhythm slice

The dependency-free transport crate ports the legacy gen.rs rhythm equations (A/B Euclidean or Chance, 1–32 independent lane steps, rotation, accent, ratchet 1–4, nudge, humanization, seeded chaos and conductor density/tension, mutation and recorded-hit overlays). Stable per-step morph thresholds choose A or B, and the reported cycle length follows the dominant side exactly as in the legacy generator. Texture mode deliberately emits no step strikes: its continuous cloud generator belongs to the audio engine. The no_std chance-density exponential uses a bounded Taylor approximation instead of std powf; no claim of bit-identical thresholds at rounding boundaries.

RhythmClock schedules one-shot lane-tagged strike events against the same sample-position Transport, with a fixed 512-event buffer and four pending strikes per lane. Swing changes the interval; humanization/nudge delay within that interval, and ratchets divide its remaining time. No ratchet crosses the next step boundary. This timing policy is provisional, not verified against the legacy engine's ratchet render. Live conductor/morph changes apply to the next evaluated step, queued strikes stay fixed; edits to the pattern require stop. Stop discards queued strikes and does not cut audio tails. No allocation, external dependencies or live host wiring. Existing basic note-on/off Sequencer is unchanged. Tests cover morph endpoints and stable thresholds, independent lengths, density, recorded overlays, repeatability, dense ratchets and partition invariance. Actual MIDI destinations, note ownership, texture clouds, recording UI and legacy reference renders remain pending.

## Portable rhythm scenes

`rhythm_scene::Scene` stores tempo, swing, conductor settings, morph, seed and all eight lanes' A/B generators and recorded overlays. The fixed 478-byte little-endian v1 format begins `ROVE-R01`; then f64 BPM, u16 swing, u32 seed, four f32 context values (morph/density/chaos/tension), followed by eight 55-byte lane rows. Each row has two generators (steps/hits/rotation as u8; chance/accent/ratchet/nudge/human as f32), mode u8, recorded and recorded-accent u32 masks. Decoder rejects unknown version, excess/truncated bytes, invalid ranges, NaN and inconsistent accents. No heap, dependencies or file access. This is rhythm configuration only: no sound state, asset bindings, destination identity, texture parameters or playing position. A restored clock always starts stopped. A host must bind the scene to an exact cartridge and use its own atomic save/recovery. `RhythmClock::lane_phase` reports normalized straight musical cycle phase from the shared clock, following the dominant A/B length; phase is available while stopped but the caller checks `running()` before generating clouds. A length change may jump phase; no independent texture clock. Tests cover exact round trips, deterministic strike output, corrupt input and shared phase. Live runtime dependency approval remains required.
