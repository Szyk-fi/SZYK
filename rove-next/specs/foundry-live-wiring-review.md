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
