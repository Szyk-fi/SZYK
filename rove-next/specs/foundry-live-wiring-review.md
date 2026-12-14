# Owner review: shared transport connection

Status: owner explicitly approved the proposed internal dependency, Cargo manifest, lockfile and dependency allowlist changes on 2026-12-14. No external dependencies or other policy changes authorized.

The transport crate already owns the deterministic basic Sequencer and Foundry
RhythmClock. The audio kit now accepts typed, sample-position percussion
strikes via the SDK and the existing persistent host. Do not copy timing code
or make each cartridge run an unrelated clock.

Minimal protected change requested:
- Add `rove-transport = { path = "../rove-transport" }` to
  `crates/rove-runtime/Cargo.toml` dependencies.
- Regenerate the workspace `Cargo.lock` with Cargo; the only dependency graph
  addition should be the internal rove-runtime -> rove-transport edge.
- Add "rove-transport" to the rove-runtime allowlist in
  `harness/boundaries.py`. Retain all other rules including the no_std
  transport boundary and the zero-new-external-dependencies requirement.
- Run the full harness on Linux and macOS and review the exact diff. This is
  an explicit architecture expansion, not a relaxation to pass failing code.

After owner approval:
1. Keep session musical time at the runtime boundary. Introduce a prepared
   clock/route state for one Foundry destination first; generated rhythm
   strikes map to the typed SDK event at the supplied offset. Use channel 2
   reserved for the sequencer; live MIDI/pad ownership remains separate.
2. Expose transport start/stop, tempo, morph and conductor parameters. Stop
   drops future strikes but lets one-shot tails decay. A suspended/closed/
   replaced destination must invalidate its binding and pending strikes.
3. Add texture clouds using the same clock phase, not a second local clock.
   The 64-strike host cap requires an explicit admission/overflow policy;
   don't silently truncate generated events or move them to a later block.
4. Save versioned pattern/route configuration alongside the exact cartridge
   identity, never implicitly resume a playing session on restore. Extend
   native controls only after command and render tests pass.
5. Verify cross-partition timing, deterministic replay, stop/close/suspend,
   MIDI independence, bounded allocations, failure handling and actual
   audio output. Measure target deadlines separately.

The owner has now explicitly approved the three exact protected-file edits above. The lockfile edge is updated directly because Cargo is unavailable in this editing environment; CI must verify the resolved graph with cargo metadata --locked. No other harness policies or upstream skill files were changed.

## Implementation: first live destination

Owner-approved dependency is implemented. The runtime owns one RhythmClock binding, configured with a portable Scene and per-lane texture settings. The clock advances only during generated PCM/audio renders, not UI polling; rhythm and texture strikes share sample positions and channel 2. A destination must advertise the SDK percussion capability and be running. Rebinding and pattern edits require stop; close, suspend and reprepare invalidate the binding. Stop clears future strikes, retains percussion tails, and keeps MIDI/pads available. The scene and eight texture triples are saved in ROVE-HOST 5 under the existing exact installed package identity and restore stopped at zero. Old checkpoint formats remain unchanged. Live tempo and conductor changes apply to future evaluated steps; texture settings and generator edits require stop. Invalid inputs are rejected. A full event buffer stops the clock, discards that block's pending strikes, renders existing tails, and reports overflow in status (no silent truncation or later delivery). No physical device callback timing guarantee.

Trusted line protocol: rhythm-bind ID (starter scene), rhythm-load ID HEX (portable scene), rhythm-start, rhythm-stop, rhythm-clear, rhythm-tempo BPM, rhythm-context MORPH DENSITY CHAOS TENSION, rhythm-lane LANE a|b MODE STEPS HITS ROT CHANCE ACCENT RATCHET NUDGE HUMAN, rhythm-swing TICKS, rhythm-texture LANE RATE SCATTER SWELL, rhythm-scene, rhythm-status. Lane indices are zero-based. The status includes target capability IDs, current generated frame/beat, tempo/macros and overflow. No auto-start on restore. The next acceptance gates are native pattern editing and actual RK3588S2 audio deadlines.

## Native performance surface

The Mac persistent session adds RHYTHM beside PLAY. It reads capability-qualified targets and the exact binary scene/texture configuration from rhythm-status; UI edits are sent only as explicit trusted commands. Bind a starter pattern to a running lane/spatial kit, PLAY/STOP, set tempo or apply conductor values, choose an independent lane and A/B generator, configure Euclidean/chance/texture, step count, hits, rotation, accent, ratchet, nudge, humanization, texture rate/scatter/swell and swing while stopped. Progress indicates generated beat, not exact played position. Existing session checkpoints include the whole rhythm configuration and restore stopped. No live graphically recorded-hit editing, MIDI clock, multi-destination routing or hardware acceptance yet. The parser rejects mismatched IDs, malformed binary scenes and inconsistent reported values. Native typecheck/parser tests added; manual GUI/audio validation remains required.
