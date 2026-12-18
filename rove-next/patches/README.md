# Voice patches: apps built from shared DSP blocks

A voice patch is an instrument assembled from the shared block library in
`crates/rove-audio/src/voice_patch/blocks.rs`, which wraps `rove-dsp`
modules unchanged. Apps reuse those blocks instead of each compiling its own
engine, and any new block added to the library can be used by every patch.

A patch is plain text, validated on the control thread by
`rove_audio::voice_patch::Spec::decode` (format in `spec.rs`). A cartridge
carries it in its `dsp` section with engine `voice_patch` and `mode program`,
like `cartridges/rove_analog_blocks-1.roveapp`. The patch names up to eight
macros; the descriptor's slots `m0`..`m7` take those names on screen.

## Contract

- Blocks are native Rust from `rove-dsp`; a patch cannot run code, touch
  files or reach the network. It only names blocks, settings and wires.
- Limits: 8 voices, 32 blocks, 8 macros, 8 KiB of text. No cycles: feedback
  will need an explicit delay block.
- Every voice owns its blocks, created at prepare. Notes, controls and
  rendering do not allocate (`tests/voice_patch.rs`).
- Voice handling matches the compiled Plaits adapter: retrigger on the same
  key, first free voice, 5 ms control ramps, modulation offsets.

## Evidence

`rove_analog.patch` wires the Plaits virtual-analog block, an ADSR and the
level math of the compiled ROVE Analog engine. Over a script of chords,
retriggers, voice stealing, a control move, modulation and releases it
renders the same samples as `plaits_va::Instrument` bit for bit
(`crates/rove-audio/tests/voice_patch.rs`).

## Block library (v1)

| Block | Inputs | Outputs | Settings |
| --- | --- | --- | --- |
| `plaits.va` | note, harmonics, timbre, morph | main, aux | |
| `adsr` | gate | env | attack, decay, release (ms), sustain |
| `mul` | a, b | out | |
| `add` | a, b | out | |

Next blocks: the other Plaits models, filters (SVF, ladder), LFOs, noise,
the Daisy and Soundpipe modules, and a delay for feedback.
