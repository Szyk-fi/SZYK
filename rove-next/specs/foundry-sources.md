# Foundry source migration, slice 1

Reference source: src/apps/foundry/sources.rs at d8fa3730ad0e204b589eef86d8fde2173bc37de5. The modal ratios (beam, plate, ring, membrane), two-pole resonance, seeded mallet excitation, decay and sub-thump pitch-drop/click/drive formulas are ported to the bounded SDK audio processor. No sample substitutes or dependencies added.

Five source indices: 0 BAR, 1 PLATE, 2 BOWL, 3 SKIN, 4 THUMP. Eight lanes, four fixed voices each, inactive/quietest replacement. MIDI 36–43 strikes lanes 1–8; keys 48+ strike lane 1 chromatically relative to C4. Notes are one-shot, channel all-notes-off cuts that channel; no voice-steal de-clicking. Source index controls round to the nearest supported integer and reprepare the kit. Material/size/damp/grit are shared strike-time controls; gain has a 5 ms ramp and separate CV offset. The current stereo mix is centered with a bounded soft clip, not the legacy room/resonator or per-lane mixer. The port retains the 12-second voice cap plus fade. Tests cover legacy ratio formulas, reproducibility, termination, multiple rates, fixed voice allocation, partition invariance and cartridge deployment. No numerical comparison against legacy full-engine render or physical performance measurement yet.

Author source: migration/foundry_sources.rovesource. Export with the existing author CLI and install explicitly. It is intentionally not an automatic starter release. No claim of full Foundry migration.

The other six sources, original lane control model, polymetric sequencer, morph, conductor, texture generation, room and resonator, note/CV outputs, UI and hardware acceptance remain outstanding. Sequencer foundation has passed CI but is not connected; dependency review required before live runtime integration.
